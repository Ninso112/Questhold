// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Gold: party rewards, redemptions and bounties (ADR 0012). Every change of `users.gold` happens
//! inside the transaction that causes it, through [`earn`] and [`spend`].

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState, activity,
    auth::AuthUser,
    error::{AppError, AppResult, Json, Query},
    features::Feature,
    game, new_id,
    paging::{check_limit, page},
    push, time,
};

pub async fn earn(db: &mut SqliteConnection, user_id: &str, amount: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE users SET gold = gold + ? WHERE id = ?",
        amount,
        user_id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Takes `amount` gold, or fails with `not_enough_gold`.
pub async fn spend(db: &mut SqliteConnection, user_id: &str, amount: i64) -> AppResult<()> {
    let done = sqlx::query!(
        "UPDATE users SET gold = gold - ?1 WHERE id = ?2 AND gold >= ?1",
        amount,
        user_id
    )
    .execute(db)
    .await?
    .rows_affected();
    if done == 1 {
        Ok(())
    } else {
        Err(AppError::conflict("not_enough_gold"))
    }
}

// ---------- rewards ----------

#[derive(Deserialize)]
pub struct ListQuery {
    #[serde(default)]
    archived: bool,
}

#[allow(clippy::too_many_arguments)]
fn reward_json(
    id: String,
    title: String,
    description: Option<String>,
    cost: i64,
    min_level: Option<i64>,
    created_by: Option<String>,
    created_at: String,
    archived_at: Option<String>,
) -> Value {
    json!({
        "id": id, "title": title, "description": description, "cost": cost, "min_level": min_level,
        "created_by": created_by, "created_at": created_at, "archived_at": archived_at,
    })
}

async fn load_reward(db: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    let r = sqlx::query!(
        "SELECT id, title, description, cost, min_level, created_by, created_at, archived_at
         FROM rewards WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok(reward_json(
        r.id,
        r.title,
        r.description,
        r.cost,
        r.min_level,
        r.created_by,
        r.created_at,
        r.archived_at,
    ))
}

pub async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Gold)?;
    let items: Vec<Value> = sqlx::query!(
        "SELECT id, title, description, cost, min_level, created_by, created_at, archived_at
         FROM rewards WHERE party_id = ? AND (archived_at IS NOT NULL) = ? ORDER BY cost, title",
        party_id,
        q.archived
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|r| {
        reward_json(
            r.id,
            r.title,
            r.description,
            r.cost,
            r.min_level,
            r.created_by,
            r.created_at,
            r.archived_at,
        )
    })
    .collect();
    Ok(axum::Json(json!({ "items": items })))
}

#[derive(Deserialize)]
pub struct RewardInput {
    title: String,
    description: Option<String>,
    cost: i64,
    min_level: Option<i64>,
}

impl RewardInput {
    fn check(self) -> AppResult<(String, Option<String>, i64, Option<i64>)> {
        let title = self.title.trim().to_owned();
        if title.is_empty() || title.chars().count() > 80 {
            return Err(AppError::invalid("title", "invalid_length"));
        }
        let description = self
            .description
            .map(|d| d.trim().to_owned())
            .filter(|d| !d.is_empty());
        if description
            .as_ref()
            .is_some_and(|d| d.chars().count() > 500)
        {
            return Err(AppError::invalid("description", "too_long"));
        }
        if !(1..=100_000).contains(&self.cost) {
            return Err(AppError::invalid("cost", "out_of_range"));
        }
        if self.min_level.is_some_and(|l| !(1..=200).contains(&l)) {
            return Err(AppError::invalid("min_level", "out_of_range"));
        }
        Ok((title, description, self.cost, self.min_level))
    }
}

pub async fn create(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<RewardInput>,
) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Gold)?;
    let party_id = user.admin_party()?;
    let (title, description, cost, min_level) = req.check()?;
    let id = new_id();
    let now = time::now_str();
    let mut conn = state.db.acquire().await?;
    sqlx::query!(
        "INSERT INTO rewards (id, party_id, title, description, cost, min_level, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        title,
        description,
        cost,
        min_level,
        user.id,
        now
    )
    .execute(&mut *conn)
    .await?;
    let reward = load_reward(&mut conn, party_id, &id).await?;
    Ok((StatusCode::CREATED, axum::Json(reward)))
}

pub async fn update(
    State(state): State<AppState>,
    user: AuthUser,
    Path(reward_id): Path<String>,
    Json(req): Json<RewardInput>,
) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Gold)?;
    let party_id = user.admin_party()?;
    let (title, description, cost, min_level) = req.check()?;
    let mut conn = state.db.acquire().await?;
    let done = sqlx::query!(
        "UPDATE rewards SET title = ?, description = ?, cost = ?, min_level = ? WHERE id = ? AND party_id = ?",
        title,
        description,
        cost,
        min_level,
        reward_id,
        party_id
    )
    .execute(&mut *conn)
    .await?
    .rows_affected();
    if done == 0 {
        return Err(AppError::not_found());
    }
    Ok(axum::Json(
        load_reward(&mut conn, party_id, &reward_id).await?,
    ))
}

pub async fn archive(
    State(state): State<AppState>,
    user: AuthUser,
    Path(reward_id): Path<String>,
) -> AppResult<StatusCode> {
    user.features.require(Feature::Gold)?;
    let party_id = user.admin_party()?;
    let now = time::now_str();
    let done = sqlx::query!(
        "UPDATE rewards SET archived_at = COALESCE(archived_at, ?) WHERE id = ? AND party_id = ?",
        now,
        reward_id,
        party_id
    )
    .execute(&state.db)
    .await?
    .rows_affected();
    if done == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

fn redemption_json(
    id: String,
    reward_id: String,
    title: String,
    user_id: Option<String>,
    cost: i64,
    created_at: String,
) -> Value {
    json!({ "id": id, "reward_id": reward_id, "title": title, "user_id": user_id, "cost": cost,
            "created_at": created_at })
}

pub async fn redeem(
    State(state): State<AppState>,
    user: AuthUser,
    Path(reward_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Gold)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let r = sqlx::query!(
        "SELECT title, cost, min_level, archived_at FROM rewards WHERE id = ? AND party_id = ?",
        reward_id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if r.archived_at.is_some() {
        return Err(AppError::conflict("archived"));
    }
    let xp = sqlx::query_scalar!("SELECT xp FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *tx)
        .await?;
    if r.min_level
        .is_some_and(|min| i64::from(game::level_for_xp(xp)) < min)
    {
        return Err(AppError::conflict("level_too_low"));
    }
    spend(&mut tx, &user.id, r.cost).await?;
    let id = new_id();
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO redemptions (id, party_id, reward_id, user_id, title, cost, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        reward_id,
        user.id,
        r.title,
        r.cost,
        now
    )
    .execute(&mut *tx)
    .await?;
    let activity = activity::add(
        &mut tx,
        party_id,
        Some(&user.id),
        "reward_redeemed",
        None,
        json!({ "reward_id": reward_id, "title": r.title, "cost": r.cost }),
    )
    .await?;
    tx.commit().await?;
    let admins = sqlx::query_scalar!(
        "SELECT id FROM users WHERE party_id = ? AND party_role = 'admin' AND id != ?",
        party_id,
        user.id
    )
    .fetch_all(&state.db)
    .await?;
    push::notify(&state, admins, push::Kind::Party, ("activity_id", activity));
    Ok((
        StatusCode::CREATED,
        axum::Json(redemption_json(
            id,
            reward_id,
            r.title,
            Some(user.id),
            r.cost,
            now,
        )),
    ))
}

#[derive(Deserialize)]
pub struct PageQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

pub async fn redemptions(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<PageQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Gold)?;
    let limit = check_limit(q.limit)?;
    let fetch = limit + 1;
    let before = q.cursor.unwrap_or_else(|| "~".into());
    let rows = sqlx::query!(
        "SELECT id, reward_id, title, user_id, cost, created_at FROM redemptions
         WHERE party_id = ? AND id < ? ORDER BY id DESC LIMIT ?",
        party_id,
        before,
        fetch
    )
    .fetch_all(&state.db)
    .await?;
    let (rows, next) = page(rows, limit, |r| r.id.clone());
    let items: Vec<Value> = rows
        .into_iter()
        .map(|r| redemption_json(r.id, r.reward_id, r.title, r.user_id, r.cost, r.created_at))
        .collect();
    Ok(axum::Json(json!({ "items": items, "next_cursor": next })))
}

/// Undoes a redemption and refunds its gold to the member, if they are still in the party.
pub async fn undo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(redemption_id): Path<String>,
) -> AppResult<StatusCode> {
    user.features.require(Feature::Gold)?;
    let party_id = user.admin_party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let r = sqlx::query!(
        "SELECT user_id, cost FROM redemptions WHERE id = ? AND party_id = ?",
        redemption_id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if let Some(member) = &r.user_id {
        earn(&mut tx, member, r.cost).await?;
    }
    sqlx::query!("DELETE FROM redemptions WHERE id = ?", redemption_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- bounties ----------

#[derive(Deserialize)]
pub struct BountyInput {
    amount: i64,
}

async fn open_quest_in_party(
    db: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
) -> AppResult<()> {
    let status = sqlx::query_scalar!(
        "SELECT status FROM quests WHERE id = ? AND party_id = ?",
        quest_id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    if status == "completed" {
        return Err(AppError::conflict("quest_already_completed"));
    }
    Ok(())
}

/// Total bounty on a quest.
pub async fn bounty_of(db: &mut SqliteConnection, quest_id: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount), 0) AS "n!: i64" FROM bounties WHERE quest_id = ?"#,
        quest_id
    )
    .fetch_one(db)
    .await?)
}

pub async fn add_bounty(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
    Json(req): Json<BountyInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Gold)?;
    if !(1..=10_000).contains(&req.amount) {
        return Err(AppError::invalid("amount", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_in_party(&mut tx, party_id, &quest_id).await?;
    spend(&mut tx, &user.id, req.amount).await?;
    sqlx::query!(
        "INSERT INTO bounties (quest_id, user_id, amount) VALUES (?, ?, ?)
         ON CONFLICT (quest_id, user_id) DO UPDATE SET amount = amount + excluded.amount",
        quest_id,
        user.id,
        req.amount
    )
    .execute(&mut *tx)
    .await?;
    let quest = crate::quests::load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

/// Takes the caller's own stake back.
pub async fn withdraw_bounty(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Gold)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_in_party(&mut tx, party_id, &quest_id).await?;
    if let Some(amount) = sqlx::query_scalar!(
        "DELETE FROM bounties WHERE quest_id = ? AND user_id = ? RETURNING amount",
        quest_id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?
    {
        earn(&mut tx, &user.id, amount).await?;
    }
    let quest = crate::quests::load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

/// Gives every stake on a quest back (the quest is deleted).
pub async fn refund_bounties(db: &mut SqliteConnection, quest_id: &str) -> AppResult<()> {
    let stakes = sqlx::query!(
        "DELETE FROM bounties WHERE quest_id = ? RETURNING user_id, amount",
        quest_id
    )
    .fetch_all(&mut *db)
    .await?;
    for s in stakes {
        earn(db, &s.user_id, s.amount).await?;
    }
    Ok(())
}
