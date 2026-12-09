// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Praise between members (ADR 0017): reactions with gold tips on feed entries, thank-you cards.

use std::{collections::HashMap, time::Duration};

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{post, put},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json},
    push,
    rewards::{earn, spend},
    time,
};

pub const REACTIONS: [&str; 5] = ["👏", "🔥", "💪", "❤️", "⭐"];
const MAX_TIP: i64 = 50;
const MAX_TIPS: i64 = 100;
const THANKS_PER_DAY: u32 = 10;

pub fn party_routes() -> Router<AppState> {
    Router::new().route("/thanks", post(thanks))
}

/// `/feed/{id}/…` routes.
pub fn feed_routes() -> Router<AppState> {
    Router::new().route("/{id}/reaction", put(react))
}

/// Adds `reactions` to feed entries.
pub async fn with_reactions(db: &mut SqliteConnection, items: &mut [Value]) -> AppResult<()> {
    let ids: Vec<&str> = items.iter().filter_map(|i| i["id"].as_str()).collect();
    let (Some(first), Some(last)) = (ids.iter().min(), ids.iter().max()) else {
        return Ok(());
    };
    let mut by_activity: HashMap<String, Vec<Value>> = HashMap::new();
    for r in sqlx::query!(
        "SELECT activity_id, user_id, emoji, tip FROM reactions
         WHERE activity_id >= ? AND activity_id <= ? ORDER BY created_at",
        first,
        last
    )
    .fetch_all(db)
    .await?
    {
        by_activity
            .entry(r.activity_id)
            .or_default()
            .push(json!({ "user_id": r.user_id, "emoji": r.emoji, "tip": r.tip }));
    }
    for item in items.iter_mut() {
        let id = item["id"].as_str().unwrap_or_default().to_owned();
        item["reactions"] = json!(by_activity.remove(&id).unwrap_or_default());
    }
    Ok(())
}

/// One feed entry of the party, with its reactions.
pub async fn activity_json(
    db: &mut SqliteConnection,
    party_id: &str,
    id: &str,
) -> AppResult<Value> {
    let a = sqlx::query!(
        "SELECT id, type AS kind, actor_id, quest_id, data, created_at FROM activities WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let mut items = [json!({
        "id": a.id, "type": a.kind, "actor_id": a.actor_id, "quest_id": a.quest_id,
        "data": serde_json::from_str::<Value>(&a.data).unwrap_or_else(|_| json!({})),
        "created_at": a.created_at,
    })];
    with_reactions(db, &mut items).await?;
    let [item] = items;
    Ok(item)
}

#[derive(Deserialize)]
struct Reaction {
    emoji: String,
    #[serde(default)]
    tip: i64,
}

/// `PUT /feed/{id}/reaction`
async fn react(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<Reaction>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    if !REACTIONS.contains(&req.emoji.as_str()) {
        return Err(AppError::invalid("emoji", "unknown"));
    }
    if !(0..=MAX_TIP).contains(&req.tip) {
        return Err(AppError::invalid("tip", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let actor = sqlx::query_scalar!(
        "SELECT actor_id FROM activities WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if actor.as_deref() == Some(user.id.as_str()) {
        return Err(AppError::new(StatusCode::FORBIDDEN, "own_activity"));
    }
    let tipped = sqlx::query_scalar!(
        "SELECT tip FROM reactions WHERE activity_id = ? AND user_id = ?",
        id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    .unwrap_or(0);
    let tip = req.tip;
    if tip > 0 {
        let Some(actor) = &actor else {
            return Err(AppError::invalid("tip", "no_actor"));
        };
        if tipped + tip > MAX_TIPS {
            return Err(AppError::conflict("tip_limit"));
        }
        spend(&mut tx, &user.id, tip).await?;
        earn(&mut tx, actor, tip).await?;
    }
    let (total, now) = (tipped + tip, time::now_str());
    sqlx::query!(
        "INSERT INTO reactions (activity_id, user_id, emoji, tip, created_at) VALUES (?1, ?2, ?3, ?4, ?5)
         ON CONFLICT (activity_id, user_id) DO UPDATE SET emoji = ?3, tip = ?4",
        id,
        user.id,
        req.emoji,
        total,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = activity_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    if let (true, Some(actor)) = (tip > 0, actor) {
        push::notify(&state, vec![actor], push::Kind::Party, ("activity_id", id));
    }
    Ok(axum::Json(body))
}

#[derive(Deserialize)]
struct Card {
    to: String,
    emoji: String,
    message: String,
    quest_id: Option<String>,
}

/// `POST /party/thanks`
async fn thanks(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<Card>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let message = req.message.trim();
    if message.is_empty() || message.chars().count() > 200 {
        return Err(AppError::invalid("message", "invalid_length"));
    }
    let emoji = req.emoji.trim();
    if emoji.is_empty() || emoji.chars().count() > 16 {
        return Err(AppError::invalid("emoji", "invalid_length"));
    }
    if req.to == user.id {
        return Err(AppError::invalid("to", "self"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let member = sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = ? AND party_id = ?",
        req.to,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if member.is_none() {
        return Err(AppError::invalid("to", "not_a_member"));
    }
    if let Some(q) = &req.quest_id {
        let found = sqlx::query_scalar!(
            "SELECT id FROM quests WHERE id = ? AND party_id = ?",
            q,
            party_id
        )
        .fetch_optional(&mut *tx)
        .await?;
        if found.is_none() {
            return Err(AppError::invalid("quest_id", "not_found"));
        }
    }
    state.limiter.check(
        &format!("thanks:{}", user.id),
        THANKS_PER_DAY,
        Duration::from_secs(24 * 3600),
    )?;
    let data = json!({ "to": req.to, "emoji": emoji, "message": message });
    let id = auth::add_activity(
        &mut tx,
        party_id,
        &user.id,
        "thanks",
        req.quest_id.as_deref(),
        data,
    )
    .await?;
    let body = activity_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(&state, vec![req.to], push::Kind::Party, ("activity_id", id));
    Ok((StatusCode::CREATED, axum::Json(body)))
}
