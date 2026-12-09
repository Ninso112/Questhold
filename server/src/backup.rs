// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Daily database backups, kept next to the database and optionally uploaded to WebDAV
//! (ADR 0015). Only the server admin sees or changes them.

use std::{path::PathBuf, time::Duration};

use axum::{extract::State, http::StatusCode, response::IntoResponse, routing::get};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    time,
};

const PREFIX: &str = "questhold-";
/// `questhold-YYYYMMDD-HHMMSS.db`
const NAME_LEN: usize = PREFIX.len() + 18;
const DAILY_HOUR: i8 = 3;

pub fn routes() -> axum::Router<AppState> {
    axum::Router::new()
        .route("/backup", get(get_backup).put(update_backup))
        .route("/backup/run", axum::routing::post(run_now))
}

async fn require_admin(state: &AppState, user: &AuthUser) -> AppResult<()> {
    let admin = sqlx::query_scalar!(
        r#"SELECT server_admin AS "a: bool" FROM users WHERE id = ?"#,
        user.id
    )
    .fetch_one(&state.db)
    .await?;
    if admin {
        Ok(())
    } else {
        Err(AppError::forbidden())
    }
}

async fn get_backup(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    require_admin(&state, &user).await?;
    Ok(axum::Json(load(&state).await?))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct BackupInput {
    webdav_enabled: bool,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    username: Option<String>,
    #[serde(default)]
    password: Option<String>,
    keep: i64,
}

async fn update_backup(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<BackupInput>,
) -> AppResult<impl IntoResponse> {
    require_admin(&state, &user).await?;
    if !(1..=90).contains(&req.keep) {
        return Err(AppError::invalid("keep", "out_of_range"));
    }
    let url = req
        .url
        .map(|u| u.trim().to_owned())
        .filter(|u| !u.is_empty());
    if let Some(url) = &url {
        let ok = reqwest::Url::parse(url)
            .is_ok_and(|u| matches!(u.scheme(), "http" | "https") && u.host().is_some());
        if !ok {
            return Err(AppError::invalid("url", "invalid"));
        }
    } else if req.webdav_enabled {
        return Err(AppError::invalid("url", "required"));
    }
    let username = req
        .username
        .map(|u| u.trim().to_owned())
        .filter(|u| !u.is_empty());
    if username.as_ref().is_some_and(|u| u.chars().count() > 200) {
        return Err(AppError::invalid("username", "too_long"));
    }
    if req
        .password
        .as_ref()
        .is_some_and(|p| p.chars().count() > 500)
    {
        return Err(AppError::invalid("password", "too_long"));
    }
    // `None` keeps the stored password, `""` removes it.
    let keep_password = req.password.is_none();
    let password = req.password.filter(|p| !p.is_empty());
    sqlx::query!(
        "UPDATE backup_settings SET webdav_enabled = ?, webdav_url = ?, webdav_username = ?,
                webdav_password = CASE WHEN ? THEN webdav_password ELSE ? END, keep = ?
         WHERE id = 1",
        req.webdav_enabled,
        url,
        username,
        keep_password,
        password,
        req.keep
    )
    .execute(&state.db)
    .await?;
    Ok(axum::Json(load(&state).await?))
}

async fn run_now(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    require_admin(&state, &user).await?;
    state
        .limiter
        .check("backup:run", 6, Duration::from_secs(3600))?;
    if !state.start("backup") {
        return Err(AppError::new(StatusCode::CONFLICT, "backup_running"));
    }
    let result = run(&state).await;
    state.done("backup");
    result?;
    Ok(axum::Json(load(&state).await?))
}

/// The scheduler's daily run, once after 03:00 UTC.
pub async fn run_due(state: &AppState, now: jiff::Timestamp) -> AppResult<()> {
    let utc = now.to_zoned_datetime(jiff::tz::TimeZone::UTC);
    if utc.hour() < DAILY_HOUR {
        return Ok(());
    }
    let today = utc.strftime("%Y-%m-%d").to_string();
    let last = sqlx::query_scalar!("SELECT last_run_at FROM backup_settings WHERE id = 1")
        .fetch_one(&state.db)
        .await?;
    if last.is_some_and(|l| l.starts_with(&today)) || !state.start("backup") {
        return Ok(());
    }
    let result = run(state).await;
    state.done("backup");
    result
}

/// Makes a copy, prunes old ones, uploads it if WebDAV is on, and stores the outcome.
async fn run(state: &AppState) -> AppResult<()> {
    let settings = sqlx::query!(
        r#"SELECT webdav_enabled AS "enabled: bool", webdav_url, webdav_username, webdav_password, keep
           FROM backup_settings WHERE id = 1"#
    )
    .fetch_one(&state.db)
    .await?;
    let keep = usize::try_from(settings.keep).unwrap_or(7);
    let name = format!(
        "{PREFIX}{}.db",
        jiff::Timestamp::now().strftime("%Y%m%d-%H%M%S")
    );
    let dir = local_dir(state).await?;
    let mut size = None;
    let mut uploaded = false;
    let outcome: Result<(), String> = async {
        tokio::fs::create_dir_all(&dir)
            .await
            .map_err(|e| format!("{}: {e}", dir.display()))?;
        let path = dir.join(&name);
        sqlx::query("VACUUM INTO ?")
            .bind(path.to_string_lossy().into_owned())
            .execute(&state.db)
            .await
            .map_err(|e| format!("copying the database: {e}"))?;
        let bytes = tokio::fs::read(&path).await.map_err(|e| e.to_string())?;
        size = i64::try_from(bytes.len()).ok();
        prune_local(&dir, keep).await;
        if settings.enabled
            && let Some(url) = &settings.webdav_url
        {
            let dav = WebDav::new(url, settings.webdav_username, settings.webdav_password);
            dav.upload(&name, bytes).await?;
            uploaded = true;
            dav.prune(keep).await?;
        }
        Ok(())
    }
    .await;
    if let Err(e) = &outcome {
        tracing::error!(error = %e, "backup failed");
    }
    let ok = outcome.is_ok();
    let error = outcome.err();
    let at = time::now_str();
    sqlx::query!(
        "UPDATE backup_settings SET last_run_at = ?, last_ok = ?, last_uploaded = ?, last_error = ?, last_size = ?
         WHERE id = 1",
        at,
        ok,
        uploaded,
        error,
        size
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

/// `auto-backups/` next to the database file.
async fn local_dir(state: &AppState) -> AppResult<PathBuf> {
    let file: String =
        sqlx::query_scalar("SELECT file FROM pragma_database_list WHERE name = 'main'")
            .fetch_one(&state.db)
            .await?;
    let parent = PathBuf::from(file)
        .parent()
        .map_or_else(std::env::temp_dir, PathBuf::from);
    Ok(parent.join("auto-backups"))
}

async fn local_copies(dir: &PathBuf) -> Vec<(String, u64, std::time::SystemTime)> {
    let mut copies = Vec::new();
    let Ok(mut entries) = tokio::fs::read_dir(dir).await else {
        return copies;
    };
    while let Ok(Some(entry)) = entries.next_entry().await {
        let name = entry.file_name().to_string_lossy().into_owned();
        if !is_copy(&name) {
            continue;
        }
        if let Ok(meta) = entry.metadata().await {
            copies.push((
                name,
                meta.len(),
                meta.modified().unwrap_or(std::time::UNIX_EPOCH),
            ));
        }
    }
    // Names sort by time; newest first.
    copies.sort_by(|a, b| b.0.cmp(&a.0));
    copies
}

async fn prune_local(dir: &PathBuf, keep: usize) {
    for (name, ..) in local_copies(dir).await.into_iter().skip(keep) {
        let _ = tokio::fs::remove_file(dir.join(name)).await;
    }
}

fn is_copy(name: &str) -> bool {
    name.len() == NAME_LEN
        && name.starts_with(PREFIX)
        && name.ends_with(".db")
        && name[PREFIX.len()..NAME_LEN - 3]
            .chars()
            .enumerate()
            .all(|(i, c)| if i == 8 { c == '-' } else { c.is_ascii_digit() })
}

async fn load(state: &AppState) -> AppResult<Value> {
    let s = sqlx::query!(
        r#"SELECT webdav_enabled AS "enabled: bool", webdav_url, webdav_username,
                  webdav_password IS NOT NULL AS "password_set!: bool", keep,
                  last_run_at, last_ok AS "last_ok: bool", last_uploaded AS "last_uploaded: bool",
                  last_error, last_size
           FROM backup_settings WHERE id = 1"#
    )
    .fetch_one(&state.db)
    .await?;
    let dir = local_dir(state).await?;
    let local: Vec<Value> = local_copies(&dir)
        .await
        .into_iter()
        .map(|(name, size, modified)| {
            let created =
                jiff::Timestamp::try_from(modified).map_or_else(|_| String::new(), time::fmt);
            json!({ "name": name, "size_bytes": size, "created_at": created })
        })
        .collect();
    let last_run = s.last_run_at.map(|at| {
        json!({
            "at": at,
            "ok": s.last_ok.unwrap_or(false),
            "uploaded": s.last_uploaded.unwrap_or(false),
            "error": s.last_error,
            "size_bytes": s.last_size,
        })
    });
    Ok(json!({
        "webdav": {
            "enabled": s.enabled,
            "url": s.webdav_url,
            "username": s.webdav_username,
            "password_set": s.password_set,
        },
        "keep": s.keep,
        "last_run": last_run,
        "local": local,
    }))
}

struct WebDav {
    client: reqwest::Client,
    base: String,
    user: Option<String>,
    password: Option<String>,
}

impl WebDav {
    fn new(url: &str, user: Option<String>, password: Option<String>) -> Self {
        // Installs ring for reqwest's rustls; a no-op once the AI client did it.
        #[allow(deprecated)]
        let _ = rustls::crypto::ring::default_provider().install_default();
        let client = reqwest::Client::builder()
            .timeout(Duration::from_secs(300))
            .user_agent(concat!("questhold-server/", env!("CARGO_PKG_VERSION")))
            .build()
            .expect("HTTP client");
        let base = if url.ends_with('/') {
            url.to_owned()
        } else {
            format!("{url}/")
        };
        Self {
            client,
            base,
            user,
            password,
        }
    }

    fn request(&self, method: reqwest::Method, name: &str) -> reqwest::RequestBuilder {
        let req = self.client.request(method, format!("{}{name}", self.base));
        match &self.user {
            Some(user) => req.basic_auth(user, self.password.as_deref()),
            None => req,
        }
    }

    async fn send(req: reqwest::RequestBuilder, what: &str) -> Result<String, String> {
        let res = req
            .send()
            .await
            .map_err(|e| format!("WebDAV {what}: {e}"))?;
        let status = res.status();
        if !status.is_success() {
            return Err(format!("WebDAV {what}: HTTP {status}"));
        }
        res.text().await.map_err(|e| format!("WebDAV {what}: {e}"))
    }

    async fn upload(&self, name: &str, bytes: Vec<u8>) -> Result<(), String> {
        Self::send(
            self.request(reqwest::Method::PUT, name).body(bytes),
            "upload",
        )
        .await?;
        Ok(())
    }

    /// Deletes Questhold copies in the folder beyond the newest `keep`.
    async fn prune(&self, keep: usize) -> Result<(), String> {
        let propfind = reqwest::Method::from_bytes(b"PROPFIND").expect("method");
        let body = Self::send(self.request(propfind, "").header("Depth", "1"), "listing").await?;
        let mut names = copy_names(&body);
        names.sort_unstable_by(|a, b| b.cmp(a));
        for name in names.into_iter().skip(keep) {
            Self::send(self.request(reqwest::Method::DELETE, &name), "delete").await?;
        }
        Ok(())
    }
}

/// Backup file names in a PROPFIND answer, each once.
fn copy_names(body: &str) -> Vec<String> {
    let mut names: Vec<String> = body
        .match_indices(PREFIX)
        .filter_map(|(i, _)| body.get(i..i + NAME_LEN))
        .filter(|n| is_copy(n))
        .map(str::to_owned)
        .collect();
    names.sort_unstable();
    names.dedup();
    names
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_copies_in_a_listing() {
        let body = r#"<d:href>/dav/Questhold/</d:href>
            <d:href>/dav/Questhold/questhold-20261208-030000.db</d:href>
            <d:href>/dav/Questhold/questhold-20261209-030000.db</d:href>
            <d:displayname>questhold-20261209-030000.db</d:displayname>
            <d:href>/dav/Questhold/questhold-notes.txt</d:href>"#;
        assert_eq!(
            copy_names(body),
            [
                "questhold-20261208-030000.db",
                "questhold-20261209-030000.db"
            ]
        );
        assert!(!is_copy("questhold-2026120x-030000.db"));
    }
}
