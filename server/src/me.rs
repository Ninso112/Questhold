// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `/me`: the signed-in user's profile, settings, password and account.

use std::time::Duration;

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
        .route(
            "/avatar",
            axum::routing::put(crate::avatar::upload).delete(crate::avatar::remove),
        )
        .route("/shields", post(crate::play::buy_shield))
        .route("/items/{key}", axum::routing::patch(crate::items::show))
        .route("/items/{key}/buy", post(crate::items::buy))
        .route("/pet", axum::routing::put(crate::items::adopt))
        .route("/pet/feed", post(crate::items::feed))
}

/// The columns [`character_json`] needs, from `users u` joined with `avatars a` and `pets p`.
pub struct CharacterRow {
    pub id: String,
    pub display_name: String,
    pub avatar_icon: Option<String>,
    pub avatar_frame: Option<String>,
    pub epithet: Option<String>,
    pub xp: i64,
    pub gold: i64,
    pub avatar_rev: Option<i64>,
    pub pet_species: Option<String>,
    pub pet_name: Option<String>,
}

/// Public game profile derived from total XP.
pub fn character_json(c: &CharacterRow) -> Value {
    let level = game::level_for_xp(c.xp);
    let pet = match (&c.pet_species, &c.pet_name) {
        (Some(species), Some(name)) => {
            let stage = game::pet_stage(level);
            let power = crate::perks::pet_power(stage);
            json!({ "species": species, "name": name, "stage": stage, "power": power })
        }
        _ => Value::Null,
    };
    json!({
        "user_id": c.id,
        "display_name": c.display_name,
        "avatar_icon": c.avatar_icon,
        "avatar_rev": c.avatar_rev,
        "avatar_frame": c.avatar_frame,
        "epithet": c.epithet,
        "level": level,
        "title_key": game::title_key(level),
        "xp": c.xp,
        "gold": c.gold,
        "level_xp_start": game::xp_for_level(level),
        "level_xp_next": game::xp_for_level(level + 1),
        "pet": pet,
    })
}

/// The character of one user (any party).
pub async fn load_character<'e>(
    db: impl sqlx::SqliteExecutor<'e>,
    user_id: &str,
) -> AppResult<Option<CharacterRow>> {
    Ok(sqlx::query_as!(
        CharacterRow,
        r#"SELECT u.id, u.display_name, u.avatar_icon, u.avatar_frame, u.epithet, u.xp, u.gold,
                  a.rev AS "avatar_rev?", p.species AS "pet_species?", p.name AS "pet_name?"
           FROM users u LEFT JOIN avatars a ON a.user_id = u.id LEFT JOIN pets p ON p.user_id = u.id
           WHERE u.id = ?"#,
        user_id
    )
    .fetch_optional(db)
    .await?)
}

pub async fn load_me(db: &mut sqlx::SqliteConnection, user_id: &str) -> AppResult<Value> {
    let character = load_character(&mut *db, user_id)
        .await?
        .ok_or_else(AppError::unauthorized)?;
    let u = sqlx::query!(
        r#"SELECT u.username, u.email, u.locale, u.party_id, u.party_role, u.created_at, u.shields,
                  u.server_admin AS "server_admin: bool",
                  notify_quest_assigned AS "quest_assigned: bool", notify_quest_completed AS "quest_completed: bool",
                  notify_level_up AS "level_up: bool", notify_chronicle AS "chronicle: bool",
                  notify_reminders AS "reminders: bool", notify_party AS "party: bool",
                  a.status AS "avatar_status?", p.time_zone AS "time_zone?"
           FROM users u LEFT JOIN avatars a ON a.user_id = u.id LEFT JOIN parties p ON p.id = u.party_id
           WHERE u.id = ?"#,
        user_id
    )
    .fetch_one(&mut *db)
    .await?;
    let free_shield = match &u.time_zone {
        Some(tz) if game::level_for_xp(character.xp) >= game::FREE_SHIELD_LEVEL => {
            crate::play::free_shield_available(&mut *db, user_id, tz).await?
        }
        _ => false,
    };
    let mut me = character_json(&character);
    let obj = me.as_object_mut().expect("object");
    obj.insert("username".into(), json!(u.username));
    obj.insert("email".into(), json!(u.email));
    obj.insert("locale".into(), json!(u.locale));
    obj.insert("party_id".into(), json!(u.party_id));
    obj.insert("party_role".into(), json!(u.party_role));
    obj.insert("server_admin".into(), json!(u.server_admin));
    obj.insert(
        "rest".into(),
        crate::household::current_rest(&mut *db, user_id).await?,
    );
    obj.insert(
        "notifications".into(),
        json!({
            "quest_assigned": u.quest_assigned,
            "quest_completed": u.quest_completed,
            "level_up": u.level_up,
            "chronicle": u.chronicle,
            "reminders": u.reminders,
            "party": u.party,
        }),
    );
    obj.insert("avatar_status".into(), json!(u.avatar_status));
    obj.insert(
        "shields".into(),
        json!({ "held": u.shields, "free_available": free_shield }),
    );
    obj.insert("created_at".into(), json!(u.created_at));
    crate::perks::me_fields(db, user_id, character.xp, u.time_zone.as_deref(), obj).await?;
    Ok(me)
}

/// For PATCH bodies: distinguishes a missing field (`None`) from an explicit `null` (`Some(None)`).
pub fn nullable<'de, D: Deserializer<'de>, T: Deserialize<'de>>(
    d: D,
) -> Result<Option<Option<T>>, D::Error> {
    Option::<T>::deserialize(d).map(Some)
}

async fn get_me(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(load_me(&mut conn, &user.id).await?))
}

#[derive(Deserialize)]
struct MeUpdate {
    display_name: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    email: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    avatar_icon: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    avatar_frame: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    epithet: Option<Option<String>>,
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
    party: Option<bool>,
}

/// A legacy icon key (`fox`) or one emoji: no letters, spaces or control characters.
fn validate_avatar(icon: Option<&str>) -> AppResult<()> {
    let ok = icon.is_none_or(|i| {
        let key = (1..=40).contains(&i.len())
            && i.chars()
                .all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-');
        let emoji = (1..=32).contains(&i.len())
            && !i.is_ascii()
            && !i
                .chars()
                .any(|c| c.is_whitespace() || c.is_control() || c.is_alphabetic());
        key || emoji
    });
    if ok {
        Ok(())
    } else {
        Err(AppError::invalid("avatar_icon", "invalid"))
    }
}

fn validate_epithet(epithet: Option<&str>, level: u32) -> AppResult<Option<String>> {
    let Some(epithet) = epithet.map(str::trim) else {
        return Ok(None);
    };
    if level < game::EPITHET_LEVEL {
        return Err(AppError::conflict("level_too_low"));
    }
    if epithet.is_empty() || epithet.chars().count() > 40 || epithet.contains(['\n', '\r']) {
        return Err(AppError::invalid("epithet", "invalid_length"));
    }
    Ok(Some(epithet.to_owned()))
}

async fn update_me(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<MeUpdate>,
) -> AppResult<impl IntoResponse> {
    if req.display_name.is_none()
        && req.email.is_none()
        && req.avatar_icon.is_none()
        && req.avatar_frame.is_none()
        && req.epithet.is_none()
        && req.locale.is_none()
        && req.notifications.is_none()
    {
        return Err(AppError::invalid("body", "empty"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let current = sqlx::query!(
        "SELECT display_name, email, avatar_icon, avatar_frame, epithet, locale, xp FROM users WHERE id = ?",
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
    let level = game::level_for_xp(current.xp);
    let avatar_frame = match req.avatar_frame {
        Some(Some(frame)) if !game::unlocked(&game::FRAMES, &frame, level) => {
            return Err(AppError::conflict("frame_locked"));
        }
        Some(frame) => frame,
        None => current.avatar_frame,
    };
    let epithet = match req.epithet {
        Some(e) => validate_epithet(e.as_deref(), level)?,
        None => current.epithet,
    };
    let locale = req.locale.unwrap_or(current.locale);
    auth::validate_locale(&locale)?;
    auth::ensure_unique(&mut tx, &user.id, None, email.as_deref()).await?;
    sqlx::query!(
        "UPDATE users SET display_name = ?, email = ?, avatar_icon = ?, avatar_frame = ?, epithet = ?, locale = ?
         WHERE id = ?",
        display_name,
        email,
        avatar_icon,
        avatar_frame,
        epithet,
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
                              notify_reminders = COALESCE(?, notify_reminders),
                              notify_party = COALESCE(?, notify_party)
             WHERE id = ?",
            n.quest_assigned,
            n.quest_completed,
            n.level_up,
            n.chronicle,
            n.reminders,
            n.party,
            user.id
        )
        .execute(&mut *tx)
        .await?;
    }
    let me = load_me(&mut tx, &user.id).await?;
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
    state.limiter.check(
        &format!("password:{}", user.id),
        10,
        Duration::from_secs(15 * 60),
    )?;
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
