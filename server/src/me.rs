// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `/me`: the signed-in user's profile, settings, password and account.

use axum::{
    Router,
    extract::State,
    http::StatusCode,
    response::IntoResponse,
    routing::{get, post},
};
use serde::{Deserialize, Deserializer};
use serde_json::{Value, json};

use crate::{
    AppState,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json},
    game, party,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(get_me).patch(update_me).delete(delete_me))
        .route("/password", post(change_password))
}

/// Public game profile derived from total XP.
pub fn character_json(
    user_id: &str,
    display_name: &str,
    avatar_icon: Option<&str>,
    xp: i64,
) -> Value {
    let level = game::level_for_xp(xp);
    json!({
        "user_id": user_id,
        "display_name": display_name,
        "avatar_icon": avatar_icon,
        "level": level,
        "title_key": game::title_key(level),
        "xp": xp,
        "level_xp_start": game::xp_for_level(level),
        "level_xp_next": game::xp_for_level(level + 1),
    })
}

pub async fn load_me<'e>(db: impl sqlx::SqliteExecutor<'e>, user_id: &str) -> AppResult<Value> {
    let u = sqlx::query!(
        r#"SELECT id, username, email, display_name, locale, avatar_icon, party_id, party_role, xp, created_at,
                  notify_quest_assigned AS "quest_assigned: bool", notify_quest_completed AS "quest_completed: bool",
                  notify_level_up AS "level_up: bool", notify_chronicle AS "chronicle: bool",
                  notify_reminders AS "reminders: bool"
           FROM users WHERE id = ?"#,
        user_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::unauthorized)?;
    let mut me = character_json(&u.id, &u.display_name, u.avatar_icon.as_deref(), u.xp);
    let obj = me.as_object_mut().expect("object");
    obj.insert("username".into(), json!(u.username));
    obj.insert("email".into(), json!(u.email));
    obj.insert("locale".into(), json!(u.locale));
    obj.insert("party_id".into(), json!(u.party_id));
    obj.insert("party_role".into(), json!(u.party_role));
    obj.insert(
        "notifications".into(),
        json!({
            "quest_assigned": u.quest_assigned,
            "quest_completed": u.quest_completed,
            "level_up": u.level_up,
            "chronicle": u.chronicle,
            "reminders": u.reminders,
        }),
    );
    obj.insert("created_at".into(), json!(u.created_at));
    Ok(me)
}

/// For PATCH bodies: distinguishes a missing field (`None`) from an explicit `null` (`Some(None)`).
pub fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

async fn get_me(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    Ok(axum::Json(load_me(&state.db, &user.id).await?))
}

#[derive(Deserialize)]
struct MeUpdate {
    display_name: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    email: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    avatar_icon: Option<Option<String>>,
    locale: Option<String>,
    notifications: Option<NotificationUpdate>,
}

/// Only the given notification types change.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NotificationUpdate {
    quest_assigned: Option<bool>,
    quest_completed: Option<bool>,
    level_up: Option<bool>,
    chronicle: Option<bool>,
    reminders: Option<bool>,
}

fn validate_avatar(icon: Option<&str>) -> AppResult<()> {
    let ok = icon.is_none_or(|i| {
        (1..=40).contains(&i.len())
            && i.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-')
    });
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid("avatar_icon", "invalid"))
    }
}

async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<MeUpdate>,
) -> AppResult<impl IntoResponse> {
    if req.display_name.is_none()
        && req.email.is_none()
        && req.avatar_icon.is_none()
        && req.locale.is_none()
        && req.notifications.is_none()
    {
        return Err(AppError::invalid("body", "empty"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let current = sqlx::query!(
        "SELECT display_name, email, avatar_icon, locale FROM users WHERE id = ?",
        user.id
    )
    .fetch_one(&mut *tx)
    .await?;
    let display_name = match req.display_name {
        Some(name) => auth::validate_display_name(&name)?,
        None => current.display_name,
    };
    let email = match req.email {
        Some(email) => auth::validate_email(email.as_deref())?,
        None => current.email,
    };
    let avatar_icon = match req.avatar_icon {
        Some(icon) => {
            validate_avatar(icon.as_deref())?;
            icon
        }
        None => current.avatar_icon,
    };
    let locale = req.locale.unwrap_or(current.locale);
    auth::validate_locale(&locale)?;
    auth::ensure_unique(&mut tx, &user.id, None, email.as_deref()).await?;
    sqlx::query!(
        "UPDATE users SET display_name = ?, email = ?, avatar_icon = ?, locale = ? WHERE id = ?",
        display_name,
        email,
        avatar_icon,
        locale,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    if let Some(n) = req.notifications {
        sqlx::query!(
            "UPDATE users SET notify_quest_assigned = COALESCE(?, notify_quest_assigned),
                              notify_quest_completed = COALESCE(?, notify_quest_completed),
                              notify_level_up = COALESCE(?, notify_level_up),
                              notify_chronicle = COALESCE(?, notify_chronicle),
                              notify_reminders = COALESCE(?, notify_reminders)
             WHERE id = ?",
            n.quest_assigned,
            n.quest_completed,
            n.level_up,
            n.chronicle,
            n.reminders,
            user.id
        )
        .execute(&mut *tx)
        .await?;
    }
    let me = load_me(&mut *tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

async fn check_password(state: &AppState, user_id: &str, password: String) -> AppResult<()> {
    let hash = sqlx::query_scalar!("SELECT password_hash FROM users WHERE id = ?", user_id)
        .fetch_one(&state.db)
        .await?;
    if auth::verify_password(password, hash).await {
        Ok(())
    } else {
        Err(AppError::new(StatusCode::FORBIDDEN, "password_incorrect"))
    }
}

#[derive(Deserialize)]
struct PasswordChange {
    current_password: String,
    new_password: String,
}

/// Changes the password, ends all sessions and returns fresh tokens for this device.
async fn change_password(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PasswordChange>,
) -> AppResult<impl IntoResponse> {
    auth::validate_password("new_password", &req.new_password)?;
    check_password(&state, &user.id, req.current_password).await?;
    let hash = auth::hash_password(req.new_password).await?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query!(
        "UPDATE users SET password_hash = ? WHERE id = ?",
        hash,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    auth::revoke_all_sessions(&mut tx, &user.id).await?;
    let (body, _) = auth::issue_tokens(&state, &mut tx, &user.id, None).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

#[derive(Deserialize)]
struct PasswordConfirmation {
    password: String,
}

async fn delete_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PasswordConfirmation>,
) -> AppResult<StatusCode> {
    check_password(&state, &user.id, req.password).await?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if user.party_id.is_some() {
        party::leave(&mut tx, &user).await?;
    }
    sqlx::query!("DELETE FROM users WHERE id = ?", user.id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
