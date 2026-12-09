// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Push notifications: device registration and "something changed" signals.
//!
//! A push carries only the event type and an id; the app fetches the details and builds the
//! notification itself, in the user's language. [`PushSender`] hides the channel (FCM today).

use std::{collections::BTreeMap, future::Future, pin::Pin, sync::Arc};

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, post},
};
use serde::Deserialize;
use serde_json::json;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    new_id, time,
};

pub mod fcm;

pub type BoxFuture<'a, T> = Pin<Box<dyn Future<Output = T> + Send + 'a>>;

/// What happened to one push.
#[derive(Debug, PartialEq, Eq)]
pub enum Delivery {
    Sent,
    /// The token is no longer valid: the device is removed.
    Unregistered,
    Failed,
}

pub trait PushSender: Send + Sync {
    /// The `platform` of devices this sender serves, as in `/api/v1/devices`.
    fn platform(&self) -> &'static str;

    fn send<'a>(
        &'a self,
        token: &'a str,
        data: &'a BTreeMap<String, String>,
    ) -> BoxFuture<'a, Delivery>;
}

/// Pushed event types; each can be switched off per user (`users.notify_*`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    QuestAssigned,
    QuestCompleted,
    LevelUp,
    Chronicle,
    /// Party events: redeemed rewards, bosses, swap offers.
    Party,
}

impl Kind {
    pub fn as_str(self) -> &'static str {
        match self {
            Kind::QuestAssigned => "quest_assigned",
            Kind::QuestCompleted => "quest_completed",
            Kind::LevelUp => "level_up",
            Kind::Chronicle => "chronicle",
            Kind::Party => "party",
        }
    }
}

/// Party members except `except` (the one who caused the event).
pub async fn members_except(
    state: &AppState,
    party_id: &str,
    except: &str,
) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM users WHERE party_id = ? AND id != ?",
        party_id,
        except
    )
    .fetch_all(&state.db)
    .await?)
}

/// Sends `kind` to every device of `users` that wants it, in the background. Never fails the request.
pub fn notify(state: &AppState, users: Vec<String>, kind: Kind, id: (&'static str, String)) {
    let Some(sender) = state.push.clone() else {
        return;
    };
    if users.is_empty() {
        return;
    }
    let db = state.db.clone();
    let data = BTreeMap::from([
        ("type".to_owned(), kind.as_str().to_owned()),
        (id.0.to_owned(), id.1),
    ]);
    tokio::spawn(async move {
        if let Err(e) = deliver(&db, sender, &users, kind, &data).await {
            tracing::warn!(error = ?e, kind = kind.as_str(), "sending pushes failed");
        }
    });
}

async fn deliver(
    db: &sqlx::SqlitePool,
    sender: Arc<dyn PushSender>,
    users: &[String],
    kind: Kind,
    data: &BTreeMap<String, String>,
) -> Result<(), sqlx::Error> {
    let platform = sender.platform();
    let kind_str = kind.as_str();
    for user in users {
        let devices = sqlx::query!(
            r#"SELECT d.id AS "id!", d.token FROM devices d JOIN users u ON u.id = d.user_id
               WHERE d.user_id = ?1 AND d.platform = ?2
                 AND CASE ?3 WHEN 'quest_assigned' THEN u.notify_quest_assigned
                             WHEN 'quest_completed' THEN u.notify_quest_completed
                             WHEN 'level_up' THEN u.notify_level_up
                             WHEN 'party' THEN u.notify_party
                             ELSE u.notify_chronicle END = 1"#,
            user,
            platform,
            kind_str
        )
        .fetch_all(db)
        .await?;
        for device in devices {
            if sender.send(&device.token, data).await == Delivery::Unregistered {
                sqlx::query!("DELETE FROM devices WHERE id = ?", device.id)
                    .execute(db)
                    .await?;
            }
        }
    }
    Ok(())
}

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", post(register))
        .route("/{device_id}", delete(unregister))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Registration {
    platform: String,
    token: String,
}

async fn register(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<Registration>,
) -> AppResult<impl IntoResponse> {
    if state
        .push
        .as_ref()
        .is_none_or(|s| s.platform() != req.platform)
    {
        return Err(AppError::invalid("platform", "unsupported"));
    }
    if req.token.is_empty() || req.token.len() > 4096 {
        return Err(AppError::invalid("token", "invalid_length"));
    }
    let id = new_id();
    let now = time::now_str();
    let device = sqlx::query!(
        r#"INSERT INTO devices (id, user_id, platform, token, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
           ON CONFLICT (token) DO UPDATE SET user_id = ?2, platform = ?3
           RETURNING id AS "id!", platform, created_at"#,
        id,
        user.id,
        req.platform,
        req.token,
        now
    )
    .fetch_one(&state.db)
    .await?;
    Ok(axum::Json(json!({
        "id": device.id,
        "platform": device.platform,
        "created_at": device.created_at,
    })))
}

async fn unregister(
    State(state): State<AppState>,
    user: AuthUser,
    Path(device_id): Path<String>,
) -> AppResult<StatusCode> {
    let removed = sqlx::query!(
        "DELETE FROM devices WHERE id = ? AND user_id = ?",
        device_id,
        user.id
    )
    .execute(&state.db)
    .await?
    .rows_affected();
    if removed == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}
