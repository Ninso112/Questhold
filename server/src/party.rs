// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `/party`: the household, its members, invites and admin actions. See ADR 0002 and 0004.

use std::time::Duration;

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, patch, post},
};
use jiff::{SignedDuration, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use crate::{
    AppState, activity,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json, OptionalJson},
    features::{self, Feature, Features},
    game, me, new_id, time,
};

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(get_party).post(create_party).patch(update_party))
        .route("/join", post(join_party))
        .route("/leave", post(leave_party))
        .route(
            "/members/{user_id}",
            patch(update_member).delete(remove_member),
        )
        .route(
            "/members/{user_id}/password-reset",
            post(create_password_reset),
        )
        .route("/members/{user_id}/profile", get(crate::hero::profile))
        .route("/members/{user_id}/deeds", get(crate::hero::deeds))
        .route("/stats", get(crate::hero::stats))
        .route(
            "/rewards",
            get(crate::rewards::list).post(crate::rewards::create),
        )
        .route(
            "/rewards/{reward_id}",
            patch(crate::rewards::update).delete(crate::rewards::archive),
        )
        .route("/rewards/{reward_id}/redeem", post(crate::rewards::redeem))
        .route("/redemptions", get(crate::rewards::redemptions))
        .route("/redemptions/{redemption_id}", delete(crate::rewards::undo))
        .route("/boss", get(crate::play::boss))
        .route(
            "/swaps",
            get(crate::play::swaps).post(crate::play::offer_swap),
        )
        .route("/swaps/{swap_id}", delete(crate::play::withdraw_swap))
        .route("/swaps/{swap_id}/accept", post(crate::play::accept_swap))
        .route("/swaps/{swap_id}/decline", post(crate::play::decline_swap))
        .route("/invites", get(list_invites).post(create_invite))
        .route("/invites/{invite_id}", delete(revoke_invite))
        .nest("/style", crate::style::routes())
        .nest("/chronicles", crate::chronicle::routes())
}

pub async fn party_json(db: &sqlx::SqlitePool, party_id: &str) -> AppResult<Value> {
    let party = sqlx::query!(
        "SELECT id, name, time_zone, chronicle_time, chronicle_when_empty, created_at FROM parties WHERE id = ?",
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let members = sqlx::query!(
        r#"SELECT u.id, u.username, u.display_name, u.avatar_icon, u.avatar_frame, u.epithet, u.xp, u.gold,
                  u.party_role AS "party_role!", u.joined_at AS "joined_at!",
                  a.rev AS "avatar_rev?", p.species AS "pet_species?", p.name AS "pet_name?"
           FROM users u LEFT JOIN avatars a ON a.user_id = u.id LEFT JOIN pets p ON p.user_id = u.id
           WHERE u.party_id = ? ORDER BY u.joined_at, u.id"#,
        party_id
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|m| {
        let mut v = me::character_json(&me::CharacterRow {
            id: m.id,
            display_name: m.display_name,
            avatar_icon: m.avatar_icon,
            avatar_frame: m.avatar_frame,
            epithet: m.epithet,
            xp: m.xp,
            gold: m.gold,
            avatar_rev: m.avatar_rev,
            pet_species: m.pet_species,
            pet_name: m.pet_name,
        });
        let obj = v.as_object_mut().expect("object");
        obj.insert("username".into(), json!(m.username));
        obj.insert("party_role".into(), json!(m.party_role));
        obj.insert("joined_at".into(), json!(m.joined_at));
        v
    })
    .collect::<Vec<_>>();
    let party_xp = sqlx::query_scalar!("SELECT xp FROM parties WHERE id = ?", party_id)
        .fetch_one(db)
        .await?;
    let level = game::party_level(party_xp);
    let features = features::load(&mut *db.acquire().await?, party_id).await?;
    Ok(json!({
        "id": party.id,
        "name": party.name,
        "time_zone": party.time_zone,
        "chronicle": { "time": party.chronicle_time, "when_empty": party.chronicle_when_empty },
        "members": members,
        "level": level,
        "title_key": game::party_title_key(level),
        "xp": party_xp,
        "features": features.json(),
        "level_xp_start": game::xp_for_level(level) * 3,
        "level_xp_next": game::xp_for_level(level + 1) * 3,
        "created_at": party.created_at,
    }))
}

fn validate_party_name(name: &str) -> AppResult<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > 60 {
        return Err(AppError::invalid("name", "invalid_length"));
    }
    Ok(name.to_owned())
}

fn validate_time_zone(tz: &str) -> AppResult<()> {
    if time::valid_time_zone(tz) {
        Ok(())
    } else {
        Err(AppError::invalid("time_zone", "unknown"))
    }
}

/// Puts `user_id` into a party with `role`, recording the join in the feed.
async fn add_member(
    tx: &mut Transaction<'_, Sqlite>,
    party_id: &str,
    user_id: &str,
    role: &str,
) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE users SET party_id = ?, party_role = ?, joined_at = ? WHERE id = ?",
        party_id,
        role,
        now,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    activity::add(
        tx,
        party_id,
        Some(user_id),
        "member_joined",
        None,
        json!({}),
    )
    .await?;
    Ok(())
}

/// Removes a user from their party. The last member leaving deletes the party; the last admin
/// cannot leave while others remain. Their open assignments and claims are released.
pub async fn leave(tx: &mut Transaction<'_, Sqlite>, user: &AuthUser) -> AppResult<()> {
    let party_id = user.party()?;
    remove_from_party(tx, party_id, &user.id).await
}

async fn remove_from_party(
    tx: &mut Transaction<'_, Sqlite>,
    party_id: &str,
    user_id: &str,
) -> AppResult<()> {
    let counts = sqlx::query!(
        r#"SELECT COUNT(*) AS "members!: i64",
                  COALESCE(SUM(party_role = 'admin'), 0) AS "admins!: i64",
                  COALESCE(SUM(id = ?1 AND party_role = 'admin'), 0) AS "is_admin!: i64"
           FROM users WHERE party_id = ?2"#,
        user_id,
        party_id
    )
    .fetch_one(&mut **tx)
    .await?;
    if counts.members > 1 && counts.is_admin == 1 && counts.admins == 1 {
        return Err(AppError::conflict("last_admin"));
    }
    sqlx::query!(
        "UPDATE users SET party_id = NULL, party_role = NULL, joined_at = NULL WHERE id = ?",
        user_id
    )
    .execute(&mut **tx)
    .await?;
    if counts.members == 1 {
        sqlx::query!("DELETE FROM parties WHERE id = ?", party_id)
            .execute(&mut **tx)
            .await?;
        return Ok(());
    }
    sqlx::query!(
        "UPDATE quests SET assignee_id = NULL WHERE party_id = ? AND status = 'open' AND assignee_id = ?",
        party_id,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "UPDATE quests SET accepted_by = NULL WHERE party_id = ? AND status = 'open' AND accepted_by = ?",
        party_id,
        user_id
    )
    .execute(&mut **tx)
    .await?;
    activity::add(tx, party_id, Some(user_id), "member_left", None, json!({})).await?;
    Ok(())
}

/// Errors with 404 unless `user_id` is a member of `party_id`; returns their role.
async fn member_role(
    tx: &mut Transaction<'_, Sqlite>,
    party_id: &str,
    user_id: &str,
) -> AppResult<String> {
    sqlx::query_scalar!(
        r#"SELECT party_role AS "party_role!" FROM users WHERE id = ? AND party_id = ?"#,
        user_id,
        party_id
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(AppError::not_found)
}

// ---------- handlers ----------

async fn get_party(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    Ok(axum::Json(party_json(&state.db, user.party()?).await?))
}

#[derive(Deserialize)]
struct PartyCreate {
    name: String,
    time_zone: String,
    /// `simple`, `standard` or `all` (the default, as for apps before ADR 0019).
    profile: Option<String>,
}

async fn create_party(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PartyCreate>,
) -> AppResult<impl IntoResponse> {
    state
        .limiter
        .check(&format!("join:{}", user.id), 10, Duration::from_secs(3600))?;
    if user.party_id.is_some() {
        return Err(AppError::conflict("already_in_party"));
    }
    let name = validate_party_name(&req.name)?;
    validate_time_zone(&req.time_zone)?;
    let profile = Features::profile(req.profile.as_deref().unwrap_or("all"))
        .ok_or_else(|| AppError::invalid("profile", "unknown"))?;
    let id = new_id();
    let now = time::now_str();
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query!(
        "INSERT INTO parties (id, name, time_zone, created_at) VALUES (?, ?, ?, ?)",
        id,
        name,
        req.time_zone,
        now
    )
    .execute(&mut *tx)
    .await?;
    add_member(&mut tx, &id, &user.id, "admin").await?;
    features::save(&mut tx, &id, profile).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        axum::Json(party_json(&state.db, &id).await?),
    ))
}

#[derive(Deserialize)]
struct PartyUpdate {
    name: Option<String>,
    time_zone: Option<String>,
    chronicle: Option<ChronicleSettings>,
    /// Systems to turn on or off; the rest stay as they are.
    features: Option<std::collections::BTreeMap<String, bool>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ChronicleSettings {
    time: Option<String>,
    when_empty: Option<String>,
}

async fn update_party(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PartyUpdate>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    if req.name.is_none()
        && req.time_zone.is_none()
        && req.chronicle.is_none()
        && req.features.is_none()
    {
        return Err(AppError::invalid("body", "empty"));
    }
    let changes = req
        .features
        .unwrap_or_default()
        .into_iter()
        .map(|(key, on)| {
            Feature::parse(&key)
                .map(|f| (f, on))
                .ok_or_else(|| AppError::invalid(&format!("features.{key}"), "unknown"))
        })
        .collect::<AppResult<Vec<_>>>()?;
    let chronicle = req.chronicle.unwrap_or(ChronicleSettings {
        time: None,
        when_empty: None,
    });
    if chronicle
        .time
        .as_deref()
        .is_some_and(|t| !time::valid_time(t))
    {
        return Err(AppError::invalid("chronicle.time", "invalid"));
    }
    if chronicle
        .when_empty
        .as_deref()
        .is_some_and(|w| !matches!(w, "encourage" | "skip"))
    {
        return Err(AppError::invalid("chronicle.when_empty", "invalid"));
    }
    let name = req.name.as_deref().map(validate_party_name).transpose()?;
    if let Some(tz) = &req.time_zone {
        validate_time_zone(tz)?;
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !changes.is_empty() {
        let mut on = features::load(&mut tx, party_id).await?;
        for (feature, value) in changes {
            on.set(feature, value);
        }
        features::save(&mut tx, party_id, on).await?;
    }
    if let Some(name) = name {
        sqlx::query!("UPDATE parties SET name = ? WHERE id = ?", name, party_id)
            .execute(&mut *tx)
            .await?;
    }
    sqlx::query!(
        "UPDATE parties SET chronicle_time = COALESCE(?, chronicle_time),
                            chronicle_when_empty = COALESCE(?, chronicle_when_empty) WHERE id = ?",
        chronicle.time,
        chronicle.when_empty,
        party_id
    )
    .execute(&mut *tx)
    .await?;
    if let Some(tz) = &req.time_zone {
        sqlx::query!(
            "UPDATE parties SET time_zone = ? WHERE id = ?",
            tz,
            party_id
        )
        .execute(&mut *tx)
        .await?;
        // Due dates are local to the party, so their instants move with the time zone.
        let quests = sqlx::query!(
            r#"SELECT id, due_date AS "due_date!", due_time FROM quests
               WHERE party_id = ? AND status = 'open' AND due_date IS NOT NULL"#,
            party_id
        )
        .fetch_all(&mut *tx)
        .await?;
        for q in quests {
            let due_at = time::due_at(&q.due_date, q.due_time.as_deref(), tz);
            sqlx::query!("UPDATE quests SET due_at = ? WHERE id = ?", due_at, q.id)
                .execute(&mut *tx)
                .await?;
        }
    }
    tx.commit().await?;
    Ok(axum::Json(party_json(&state.db, party_id).await?))
}

#[derive(Deserialize)]
struct JoinRequest {
    invite_code: String,
}

async fn join_party(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<JoinRequest>,
) -> AppResult<impl IntoResponse> {
    if user.party_id.is_some() {
        return Err(AppError::conflict("already_in_party"));
    }
    state
        .limiter
        .check(&format!("join:{}", user.id), 10, Duration::from_secs(3600))?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let party_id = auth::redeem_invite(&mut tx, &req.invite_code).await?;
    add_member(&mut tx, &party_id, &user.id, "member").await?;
    tx.commit().await?;
    Ok(axum::Json(party_json(&state.db, &party_id).await?))
}

async fn leave_party(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    leave(&mut tx, &user).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct MemberUpdate {
    party_role: String,
}

async fn update_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
    Json(req): Json<MemberUpdate>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    if !matches!(req.party_role.as_str(), "admin" | "member") {
        return Err(AppError::invalid("party_role", "invalid"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let role = member_role(&mut tx, party_id, &target).await?;
    if role == "admin" && req.party_role == "member" {
        let admins = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM users WHERE party_id = ? AND party_role = 'admin'"#,
            party_id
        )
        .fetch_one(&mut *tx)
        .await?;
        if admins == 1 {
            return Err(AppError::conflict("last_admin"));
        }
    }
    sqlx::query!(
        "UPDATE users SET party_role = ? WHERE id = ?",
        req.party_role,
        target
    )
    .execute(&mut *tx)
    .await?;
    tx.commit().await?;
    let party = party_json(&state.db, party_id).await?;
    let member = party["members"]
        .as_array()
        .and_then(|m| m.iter().find(|m| m["user_id"] == target.as_str()))
        .cloned();
    Ok(axum::Json(member.ok_or_else(AppError::not_found)?))
}

async fn remove_member(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.admin_party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    member_role(&mut tx, party_id, &target).await?;
    remove_from_party(&mut tx, party_id, &target).await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_password_reset(
    State(state): State<AppState>,
    user: AuthUser,
    Path(target): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    member_role(&mut tx, party_id, &target).await?;
    // A reset code would hand the server's backup settings to a party admin (audit SEC1).
    let server_admin = sqlx::query_scalar!(
        r#"SELECT server_admin AS "a: bool" FROM users WHERE id = ?"#,
        target
    )
    .fetch_one(&mut *tx)
    .await?;
    if server_admin && target != user.id {
        return Err(AppError::forbidden_because("server_admin_protected"));
    }
    let (code, expires_at) = auth::issue_reset_code(&mut tx, &target, Some(&user.id)).await?;
    tx.commit().await?;
    Ok((
        StatusCode::CREATED,
        axum::Json(json!({ "code": code, "expires_at": expires_at })),
    ))
}

fn invite_json(
    id: String,
    code: String,
    created_by: Option<String>,
    expires_at: String,
    max_uses: i64,
    uses: i64,
    created_at: String,
) -> Value {
    json!({
        "id": id, "code": code, "created_by": created_by, "expires_at": expires_at,
        "max_uses": max_uses, "uses": uses, "created_at": created_at,
    })
}

async fn list_invites(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    let now = time::now_str();
    let items: Vec<Value> = sqlx::query!(
        "SELECT id, code, created_by, expires_at, max_uses, uses, created_at FROM invites
         WHERE party_id = ? AND revoked_at IS NULL AND expires_at > ? AND uses < max_uses
         ORDER BY created_at DESC",
        party_id,
        now
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|i| {
        invite_json(
            i.id,
            i.code,
            i.created_by,
            i.expires_at,
            i.max_uses,
            i.uses,
            i.created_at,
        )
    })
    .collect();
    Ok(axum::Json(json!({ "items": items })))
}

#[derive(Deserialize)]
struct InviteCreate {
    #[serde(default = "default_invite_hours")]
    expires_in_hours: i64,
    #[serde(default = "default_invite_uses")]
    max_uses: i64,
}

impl Default for InviteCreate {
    fn default() -> Self {
        Self {
            expires_in_hours: default_invite_hours(),
            max_uses: default_invite_uses(),
        }
    }
}

fn default_invite_hours() -> i64 {
    168
}

fn default_invite_uses() -> i64 {
    1
}

async fn create_invite(
    State(state): State<AppState>,
    user: AuthUser,
    OptionalJson(req): OptionalJson<InviteCreate>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.admin_party()?;
    if !(1..=720).contains(&req.expires_in_hours) {
        return Err(AppError::invalid("expires_in_hours", "out_of_range"));
    }
    if !(1..=20).contains(&req.max_uses) {
        return Err(AppError::invalid("max_uses", "out_of_range"));
    }
    let id = new_id();
    let code = auth::random_code();
    let now = time::now_str();
    let expires_at = time::in_from_now(SignedDuration::from_hours(req.expires_in_hours));
    sqlx::query!(
        "INSERT INTO invites (id, party_id, code, created_by, expires_at, max_uses, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        code,
        user.id,
        expires_at,
        req.max_uses,
        now
    )
    .execute(&state.db)
    .await?;
    Ok((
        StatusCode::CREATED,
        axum::Json(invite_json(
            id,
            code,
            Some(user.id),
            expires_at,
            req.max_uses,
            0,
            now,
        )),
    ))
}

async fn revoke_invite(
    State(state): State<AppState>,
    user: AuthUser,
    Path(invite_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.admin_party()?;
    let now = time::now_str();
    let done = sqlx::query!(
        "UPDATE invites SET revoked_at = ? WHERE id = ? AND party_id = ? AND revoked_at IS NULL",
        now,
        invite_id,
        party_id
    )
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---------- helpers for every game system ----------

/// The party's time zone; UTC if the stored name is unknown.
pub async fn time_zone(db: &mut SqliteConnection, party_id: &str) -> AppResult<TimeZone> {
    let name = sqlx::query_scalar!("SELECT time_zone FROM parties WHERE id = ?", party_id)
        .fetch_one(db)
        .await?;
    Ok(TimeZone::get(&name).unwrap_or(TimeZone::UTC))
}

/// Whether `user_id` belongs to the party.
pub async fn is_member(
    db: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = ? AND party_id = ?",
        user_id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

/// How many members the party has.
pub async fn member_count(db: &mut SqliteConnection, party_id: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM users WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(db)
    .await?)
}
