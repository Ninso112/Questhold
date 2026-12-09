// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Authentication: password hashing, access tokens (HS256 JWT), rotating refresh tokens,
//! the `AuthUser` extractor and the `/auth` endpoints. See ADR 0004.

use std::{
    net::{IpAddr, SocketAddr},
    sync::LazyLock,
    time::Duration,
};

use argon2::{Argon2, PasswordHasher, PasswordVerifier};
use axum::{
    Router,
    extract::{ConnectInfo, FromRequestParts, State},
    http::{StatusCode, header, request::Parts},
    response::IntoResponse,
    routing::post,
};
use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};
use hmac::{Hmac, KeyInit, Mac};
use jiff::SignedDuration;
use serde::Deserialize;
use serde_json::{Value, json};
use sha2::{Digest, Sha256};
use sqlx::{Sqlite, Transaction};

use crate::{
    AppState, activity,
    error::{AppError, AppResult, Json},
    features::{Feature, Features},
    i18n, me, new_id, time,
};

const ACCESS_TOKEN_SECS: i64 = 15 * 60;
const REFRESH_TOKEN_DAYS: i64 = 90;
/// Seconds a rotated refresh token still works once, for a client whose answer got lost.
const REUSE_GRACE_SECS: i64 = 30;
const MIN_PASSWORD_LEN: usize = 10;
const MAX_PASSWORD_LEN: usize = 256;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/register", post(register))
        .route("/login", post(login))
        .route("/refresh", post(refresh))
        .route("/logout", post(logout))
        .route("/password-reset", post(reset_password))
}

// ---------- crypto helpers ----------

pub async fn hash_password(password: String) -> AppResult<String> {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .hash_password(password.as_bytes())
            .map(|h| h.to_string())
    })
    .await
    .map_err(|_| AppError::internal())?
    .map_err(|_| AppError::internal())
}

pub async fn verify_password(password: String, hash: String) -> bool {
    tokio::task::spawn_blocking(move || {
        Argon2::default()
            .verify_password(password.as_bytes(), hash.as_str())
            .is_ok()
    })
    .await
    .unwrap_or(false)
}

/// Hash compared against when a login name is unknown, so both cases take the same time.
static DUMMY_HASH: LazyLock<String> = LazyLock::new(|| {
    Argon2::default()
        .hash_password(b"questhold-dummy-password")
        .expect("hashing works")
        .to_string()
});

pub fn sha256_hex(input: &str) -> String {
    Sha256::digest(input.as_bytes())
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect()
}

/// 256 random bits, base64url.
pub fn random_token() -> String {
    let mut bytes = [0u8; 32];
    rand::fill(&mut bytes);
    B64.encode(bytes)
}

/// Human-friendly code like `K7QX-M2PA` (Crockford base32, 40 bits).
pub fn random_code() -> String {
    const ALPHABET: &[u8] = b"0123456789ABCDEFGHJKMNPQRSTVWXYZ";
    let chars: String = (0..8)
        .map(|_| ALPHABET[rand::random_range(0..ALPHABET.len())] as char)
        .collect();
    format!("{}-{}", &chars[..4], &chars[4..])
}

/// Normalizes user-typed codes: case, spaces and dashes don't matter.
pub fn normalize_code(input: &str) -> String {
    let chars: String = input
        .chars()
        .filter(char::is_ascii_alphanumeric)
        .map(|c| c.to_ascii_uppercase())
        .collect();
    if chars.len() == 8 {
        format!("{}-{}", &chars[..4], &chars[4..])
    } else {
        chars
    }
}

pub fn validate_password(field: &str, password: &str) -> AppResult<()> {
    let len = password.chars().count();
    if len < MIN_PASSWORD_LEN {
        return Err(AppError::invalid(field, "too_short"));
    }
    if len > MAX_PASSWORD_LEN {
        return Err(AppError::invalid(field, "too_long"));
    }
    Ok(())
}

// ---------- access tokens ----------

type HmacSha256 = Hmac<Sha256>;

fn sign(secret: &[u8], data: &str) -> Vec<u8> {
    let mut mac = HmacSha256::new_from_slice(secret).expect("HMAC accepts any key length");
    mac.update(data.as_bytes());
    mac.finalize().into_bytes().to_vec()
}

pub fn create_access_token(secret: &[u8], user_id: &str) -> String {
    let now = time::now().as_second();
    let header = B64.encode(br#"{"alg":"HS256","typ":"JWT"}"#);
    let claims = B64
        .encode(json!({ "sub": user_id, "iat": now, "exp": now + ACCESS_TOKEN_SECS }).to_string());
    let data = format!("{header}.{claims}");
    let signature = B64.encode(sign(secret, &data));
    format!("{data}.{signature}")
}

/// Returns the user id if the token is authentic and not expired.
pub fn verify_access_token(secret: &[u8], token: &str) -> Option<String> {
    let (data, signature) = token.rsplit_once('.')?;
    let (header, claims) = data.split_once('.')?;
    let mut mac = HmacSha256::new_from_slice(secret).ok()?;
    mac.update(data.as_bytes());
    mac.verify_slice(&B64.decode(signature).ok()?).ok()?;
    let header: Value = serde_json::from_slice(&B64.decode(header).ok()?).ok()?;
    if header["alg"] != "HS256" {
        return None;
    }
    let claims: Value = serde_json::from_slice(&B64.decode(claims).ok()?).ok()?;
    if claims["exp"].as_i64()? <= time::now().as_second() {
        return None;
    }
    claims["sub"].as_str().map(str::to_owned)
}

// ---------- extractors ----------

/// The signed-in user, loaded fresh from the database on every request.
pub struct AuthUser {
    pub id: String,
    pub party_id: Option<String>,
    pub party_role: Option<String>,
    /// The optional systems that are on in the party (all without a party).
    pub features: Features,
}

impl AuthUser {
    pub fn party(&self) -> AppResult<&str> {
        self.party_id.as_deref().ok_or_else(AppError::no_party)
    }

    /// The party id, if `feature` is on there; `feature_disabled` otherwise.
    pub fn party_with(&self, feature: Feature) -> AppResult<&str> {
        let party = self.party()?;
        self.features.require(feature)?;
        Ok(party)
    }

    /// The party id, if the user is its admin.
    pub fn admin_party(&self) -> AppResult<&str> {
        let party = self.party()?;
        if self.party_role.as_deref() == Some("admin") {
            Ok(party)
        } else {
            Err(AppError::forbidden())
        }
    }
}

impl FromRequestParts<AppState> for AuthUser {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let token = parts
            .headers
            .get(header::AUTHORIZATION)
            .and_then(|v| v.to_str().ok())
            .and_then(|v| v.strip_prefix("Bearer "))
            .ok_or_else(AppError::unauthorized)?;
        let user_id = verify_access_token(&state.config.jwt_secret, token)
            .ok_or_else(AppError::unauthorized)?;
        let row = sqlx::query!(
            "SELECT id, party_id, party_role,
                    (SELECT group_concat(feature) FROM party_features_off o WHERE o.party_id = u.party_id) AS off
             FROM users u WHERE id = ?",
            user_id
        )
        .fetch_optional(&state.db)
        .await?
        .ok_or_else(AppError::unauthorized)?;
        Ok(Self {
            id: row.id,
            party_id: row.party_id,
            party_role: row.party_role,
            features: Features::from_off_list(row.off.as_deref()),
        })
    }
}

/// Client IP for rate limiting; X-Forwarded-For (last hop) only when `trust_proxy` is set.
pub struct ClientIp(pub String);

impl FromRequestParts<AppState> for ClientIp {
    type Rejection = AppError;

    async fn from_request_parts(
        parts: &mut Parts,
        state: &AppState,
    ) -> Result<Self, Self::Rejection> {
        let forwarded = state
            .config
            .trust_proxy
            .then(|| {
                parts
                    .headers
                    .get("x-forwarded-for")?
                    .to_str()
                    .ok()?
                    .rsplit(',')
                    .next()?
                    .trim()
                    .parse::<IpAddr>()
                    .ok()
            })
            .flatten();
        let peer = parts
            .extensions
            .get::<ConnectInfo<SocketAddr>>()
            .map(|c| c.0.ip());
        Ok(Self(
            forwarded
                .or(peer)
                .map_or_else(|| "unknown".into(), |ip| ip.to_string()),
        ))
    }
}

// ---------- sessions ----------

/// Creates a refresh token (new family unless given); returns the auth response and the token's row id.
pub async fn issue_tokens(
    state: &AppState,
    tx: &mut Transaction<'_, Sqlite>,
    user_id: &str,
    family: Option<&str>,
) -> AppResult<(Value, String)> {
    let refresh_token = random_token();
    let token_hash = sha256_hex(&refresh_token);
    let id = new_id();
    let family = family.map_or_else(new_id, str::to_owned);
    let expires_at = time::in_from_now(SignedDuration::from_hours(24 * REFRESH_TOKEN_DAYS));
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO refresh_tokens (id, user_id, family_id, token_hash, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        id,
        user_id,
        family,
        token_hash,
        expires_at,
        now
    )
    .execute(&mut **tx)
    .await?;
    let body = json!({
        "access_token": create_access_token(&state.config.jwt_secret, user_id),
        "token_type": "Bearer",
        "expires_in": ACCESS_TOKEN_SECS,
        "refresh_token": refresh_token,
        "refresh_expires_at": expires_at,
        "user": me::load_me(tx, user_id).await?,
    });
    Ok((body, id))
}

pub async fn revoke_all_sessions(tx: &mut Transaction<'_, Sqlite>, user_id: &str) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE refresh_tokens SET revoked_at = ? WHERE user_id = ? AND revoked_at IS NULL",
        now,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Stores a one-time password-reset code for `user_id`, valid for a day; returns it and its expiry.
pub async fn issue_reset_code(
    conn: &mut sqlx::SqliteConnection,
    user_id: &str,
    created_by: Option<&str>,
) -> AppResult<(String, String)> {
    let code = random_code();
    let code_hash = sha256_hex(&code);
    let id = new_id();
    let now = time::now_str();
    let expires_at = time::in_from_now(SignedDuration::from_hours(24));
    sqlx::query!(
        "INSERT INTO password_resets (id, user_id, code_hash, created_by, expires_at, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        id,
        user_id,
        code_hash,
        created_by,
        expires_at,
        now
    )
    .execute(conn)
    .await?;
    Ok((code, expires_at))
}

// ---------- invites ----------

/// Uses one slot of a valid invite and returns its party id.
pub async fn redeem_invite(tx: &mut Transaction<'_, Sqlite>, code: &str) -> AppResult<String> {
    let code = normalize_code(code);
    let now = time::now_str();
    let invite = sqlx::query!(
        "UPDATE invites SET uses = uses + 1
         WHERE code = ? AND revoked_at IS NULL AND expires_at > ? AND uses < max_uses
         RETURNING party_id",
        code,
        now
    )
    .fetch_optional(&mut **tx)
    .await?;
    invite
        .map(|i| i.party_id)
        .ok_or_else(|| AppError::forbidden_because("invite_invalid"))
}

// ---------- handlers ----------

#[derive(Deserialize)]
struct RegisterRequest {
    username: String,
    password: String,
    display_name: String,
    #[serde(default)]
    email: Option<String>,
    locale: String,
    #[serde(default)]
    invite_code: Option<String>,
    #[serde(default)]
    setup_code: Option<String>,
}

pub fn validate_username(username: &str) -> AppResult<()> {
    let ok = (3..=32).contains(&username.len())
        && username
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | '-'));
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid("username", "invalid"))
    }
}

pub fn validate_display_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 40 {
        return Err(AppError::invalid("display_name", "invalid_length"));
    }
    Ok(name.to_owned())
}

pub fn validate_email(email: Option<&str>) -> AppResult<Option<String>> {
    let Some(email) = email.map(str::trim).filter(|e| !e.is_empty()) else {
        return Ok(None);
    };
    let valid = email.len() <= 254
        && email
            .split_once('@')
            .is_some_and(|(local, domain)| !local.is_empty() && domain.contains('.'))
        && !email.contains(char::is_whitespace);
    if valid {
        Ok(Some(email.to_owned()))
    } else {
        Err(AppError::invalid("email", "invalid"))
    }
}

pub fn validate_locale(locale: &str) -> AppResult<()> {
    if i18n::is_supported(locale) {
        Ok(())
    } else {
        Err(AppError::invalid("locale", "unsupported"))
    }
}

/// Errors if username or email belong to another user.
pub async fn ensure_unique(
    tx: &mut Transaction<'_, Sqlite>,
    user_id: &str,
    username: Option<&str>,
    email: Option<&str>,
) -> AppResult<()> {
    if let Some(username) = username
        && sqlx::query!(
            "SELECT id FROM users WHERE lower(username) = lower(?) AND id != ?",
            username,
            user_id
        )
        .fetch_optional(&mut **tx)
        .await?
        .is_some()
    {
        return Err(AppError::conflict("username_taken"));
    }
    if let Some(email) = email
        && sqlx::query!(
            "SELECT id FROM users WHERE lower(email) = lower(?) AND id != ?",
            email,
            user_id
        )
        .fetch_optional(&mut **tx)
        .await?
        .is_some()
    {
        return Err(AppError::conflict("email_taken"));
    }
    Ok(())
}

async fn register(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<RegisterRequest>,
) -> AppResult<impl IntoResponse> {
    state
        .limiter
        .check(&format!("register:{ip}"), 10, Duration::from_secs(3600))?;
    validate_username(&req.username)?;
    validate_password("password", &req.password)?;
    let display_name = validate_display_name(&req.display_name)?;
    let email = validate_email(req.email.as_deref())?;
    validate_locale(&req.locale)?;
    let password_hash = hash_password(req.password).await?;

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut server_admin = false;
    let party_id = if let Some(code) = req.invite_code.as_deref().filter(|c| !c.is_empty()) {
        Some(redeem_invite(&mut tx, code).await?)
    } else if let Some(code) = req.setup_code.as_deref().filter(|c| !c.is_empty()) {
        let users = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM users"#)
            .fetch_one(&mut *tx)
            .await?;
        let valid = users == 0
            && state
                .config
                .setup_code
                .as_deref()
                .is_some_and(|s| normalize_code(s) == normalize_code(code));
        if !valid {
            return Err(AppError::forbidden_because("setup_code_invalid"));
        }
        server_admin = true;
        None
    } else if state.config.open_registration {
        None
    } else {
        return Err(AppError::forbidden_because("invite_required"));
    };
    ensure_unique(&mut tx, "", Some(&req.username), email.as_deref()).await?;

    let id = new_id();
    let now = time::now_str();
    let role = party_id.as_ref().map(|_| "member");
    let joined_at = party_id.as_ref().map(|_| now.clone());
    sqlx::query!(
        "INSERT INTO users (id, username, email, display_name, password_hash, locale, party_id, party_role, joined_at, created_at, server_admin)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        req.username,
        email,
        display_name,
        password_hash,
        req.locale,
        party_id,
        role,
        joined_at,
        now,
        server_admin
    )
    .execute(&mut *tx)
    .await?;
    if let Some(party_id) = &party_id {
        activity::add(
            &mut tx,
            party_id,
            Some(&id),
            "member_joined",
            None,
            json!({}),
        )
        .await?;
    }
    let (body, _) = issue_tokens(&state, &mut tx, &id, None).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(body)))
}

#[derive(Deserialize)]
struct LoginRequest {
    login: String,
    password: String,
}

async fn login(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<LoginRequest>,
) -> AppResult<impl IntoResponse> {
    let window = Duration::from_secs(15 * 60);
    state.limiter.check(&format!("login-ip:{ip}"), 30, window)?;
    state.limiter.check(
        &format!("login:{}", req.login.trim().to_lowercase()),
        10,
        window,
    )?;
    let login = req.login.trim();
    let user = sqlx::query!(
        "SELECT id, password_hash FROM users WHERE lower(username) = lower(?1) OR lower(email) = lower(?1)",
        login
    )
    .fetch_optional(&state.db)
    .await?;
    let (id, hash) = match user {
        Some(u) => (Some(u.id), u.password_hash),
        None => (None, DUMMY_HASH.clone()),
    };
    let valid = verify_password(req.password, hash).await;
    let Some(id) = id.filter(|_| valid) else {
        return Err(AppError::new(
            StatusCode::UNAUTHORIZED,
            "invalid_credentials",
        ));
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (body, _) = issue_tokens(&state, &mut tx, &id, None).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

#[derive(Deserialize)]
struct RefreshRequest {
    refresh_token: String,
}

async fn refresh(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<RefreshRequest>,
) -> AppResult<impl IntoResponse> {
    state
        .limiter
        .check(&format!("refresh:{ip}"), 120, Duration::from_secs(15 * 60))?;
    let invalid = || AppError::new(StatusCode::UNAUTHORIZED, "refresh_token_invalid");
    let token_hash = sha256_hex(&req.refresh_token);
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let Some(row) = sqlx::query!(
        "SELECT id, user_id, family_id, expires_at, revoked_at, replaced_by FROM refresh_tokens WHERE token_hash = ?",
        token_hash
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Err(invalid());
    };
    // A client whose answer got lost retries with the token it still has: within a short grace
    // period it gets a new pair, and the unused one it never saw is revoked (audit SEC6).
    let retry = match (&row.revoked_at, &row.replaced_by) {
        (None, Some(next)) => sqlx::query_scalar!(
            "SELECT id FROM refresh_tokens WHERE id = ? AND revoked_at IS NULL AND replaced_by IS NULL
               AND created_at >= ?",
            next,
            time::fmt(time::now() - SignedDuration::from_secs(REUSE_GRACE_SECS))
        )
        .fetch_optional(&mut *tx)
        .await?
        .is_some(),
        _ => false,
    };
    if retry {
        let now = time::now_str();
        sqlx::query!(
            "UPDATE refresh_tokens SET revoked_at = ? WHERE id = ?",
            now,
            row.replaced_by
        )
        .execute(&mut *tx)
        .await?;
    } else if row.revoked_at.is_some() || row.replaced_by.is_some() {
        // Reuse of a rotated token: someone else may hold the session, so end it.
        let now = time::now_str();
        sqlx::query!(
            "UPDATE refresh_tokens SET revoked_at = ? WHERE family_id = ? AND revoked_at IS NULL",
            now,
            row.family_id
        )
        .execute(&mut *tx)
        .await?;
        tx.commit().await?;
        tracing::warn!(user_id = %row.user_id, "refresh token reuse detected, session revoked");
        return Err(invalid());
    }
    if time::is_past(&row.expires_at) {
        return Err(invalid());
    }
    let (body, new_id) = issue_tokens(&state, &mut tx, &row.user_id, Some(&row.family_id)).await?;
    sqlx::query!(
        "UPDATE refresh_tokens SET replaced_by = ? WHERE id = ?",
        new_id,
        row.id
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

async fn logout(
    State(state): State<AppState>,
    Json(req): Json<RefreshRequest>,
) -> AppResult<StatusCode> {
    let token_hash = sha256_hex(&req.refresh_token);
    let now = time::now_str();
    sqlx::query!(
        "UPDATE refresh_tokens SET revoked_at = ?
         WHERE revoked_at IS NULL AND family_id = (SELECT family_id FROM refresh_tokens WHERE token_hash = ?)",
        now,
        token_hash
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PasswordResetRequest {
    username: String,
    code: String,
    new_password: String,
}

async fn reset_password(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Json(req): Json<PasswordResetRequest>,
) -> AppResult<StatusCode> {
    let window = Duration::from_secs(3600);
    state.limiter.check(&format!("reset-ip:{ip}"), 20, window)?;
    state.limiter.check(
        &format!("reset:{}", req.username.trim().to_lowercase()),
        5,
        window,
    )?;
    validate_password("new_password", &req.new_password)?;
    let invalid = || AppError::forbidden_because("reset_code_invalid");
    let password_hash = hash_password(req.new_password).await?;
    let code_hash = sha256_hex(&normalize_code(&req.code));
    let now = time::now_str();
    let username = req.username.trim();

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let reset = sqlx::query!(
        "UPDATE password_resets SET used_at = ?1
         WHERE code_hash = ?2 AND used_at IS NULL AND expires_at > ?1
           AND user_id = (SELECT id FROM users WHERE lower(username) = lower(?3))
         RETURNING user_id",
        now,
        code_hash,
        username
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(invalid)?;
    sqlx::query!(
        "UPDATE users SET password_hash = ? WHERE id = ?",
        password_hash,
        reset.user_id
    )
    .execute(&mut *tx)
    .await?;
    revoke_all_sessions(&mut tx, &reset.user_id).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn access_token_roundtrip_and_tampering() {
        let secret = b"0123456789abcdef0123456789abcdef";
        let token = create_access_token(secret, "user-1");
        assert_eq!(
            verify_access_token(secret, &token).as_deref(),
            Some("user-1")
        );
        assert!(verify_access_token(b"another-secret-another-secret-xx", &token).is_none());
        let (data, sig) = token.rsplit_once('.').unwrap();
        let forged_claims = B64.encode(json!({ "sub": "admin", "exp": i64::MAX }).to_string());
        let header = data.split_once('.').unwrap().0;
        assert!(verify_access_token(secret, &format!("{header}.{forged_claims}.{sig}")).is_none());
        assert!(verify_access_token(secret, "garbage").is_none());
    }

    #[test]
    fn codes() {
        let code = random_code();
        assert_eq!(code.len(), 9);
        assert_eq!(normalize_code(&code.to_lowercase().replace('-', " ")), code);
        assert_eq!(normalize_code("k7qx m2pa"), "K7QX-M2PA");
    }
}
