// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Quest swaps between two members.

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
    error::{AppError, AppResult, Json},
    features::Feature,
    new_id, push, time,
};

#[derive(Deserialize)]
pub struct SwapOffer {
    to_user_id: String,
    give_quest_id: String,
    take_quest_id: String,
}

/// Whether an open quest of the party is `user_id`'s: assigned to them, or claimed by them.
async fn belongs_to(
    db: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
    user_id: &str,
) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM quests WHERE id = ?1 AND party_id = ?2 AND status = 'open'
           AND (assignee_id = ?3 OR (assignee_id IS NULL AND accepted_by = ?3))",
        quest_id,
        party_id,
        user_id
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

struct SwapRow {
    id: String,
    from_user: String,
    to_user: String,
    give_quest_id: String,
    take_quest_id: String,
    status: String,
    created_at: String,
    decided_at: Option<String>,
    give_title: String,
    take_title: String,
}

impl SwapRow {
    fn json(self) -> Value {
        json!({
            "id": self.id, "from_user_id": self.from_user, "to_user_id": self.to_user,
            "give": { "quest_id": self.give_quest_id, "title": self.give_title },
            "take": { "quest_id": self.take_quest_id, "title": self.take_title },
            "status": self.status, "created_at": self.created_at, "decided_at": self.decided_at,
        })
    }
}

async fn swap_json(db: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    Ok(sqlx::query_as!(
        SwapRow,
        r#"SELECT s.id, s.from_user, s.to_user, s.give_quest_id, s.take_quest_id, s.status, s.created_at,
                  s.decided_at, g.title AS give_title, t.title AS take_title
           FROM swaps s JOIN quests g ON g.id = s.give_quest_id JOIN quests t ON t.id = s.take_quest_id
           WHERE s.id = ? AND s.party_id = ?"#,
        id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?
    .json())
}

/// `GET /party/swaps`: open offers to or from the caller.
pub async fn swaps(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Swaps)?;
    let items: Vec<Value> = sqlx::query_as!(
        SwapRow,
        r#"SELECT s.id, s.from_user, s.to_user, s.give_quest_id, s.take_quest_id, s.status, s.created_at,
                  s.decided_at, g.title AS give_title, t.title AS take_title
           FROM swaps s JOIN quests g ON g.id = s.give_quest_id JOIN quests t ON t.id = s.take_quest_id
           WHERE s.party_id = ?1 AND s.status = 'pending' AND (s.from_user = ?2 OR s.to_user = ?2)
           ORDER BY s.created_at DESC, s.id DESC"#,
        party_id,
        user.id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(SwapRow::json)
    .collect();
    Ok(axum::Json(json!({ "items": items })))
}

pub async fn offer_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SwapOffer>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Swaps)?;
    if req.to_user_id == user.id {
        return Err(AppError::invalid("to_user_id", "self"));
    }
    if req.give_quest_id == req.take_quest_id {
        return Err(AppError::invalid("take_quest_id", "same_quest"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !belongs_to(&mut tx, party_id, &req.give_quest_id, &user.id).await? {
        return Err(AppError::invalid("give_quest_id", "not_yours"));
    }
    if !belongs_to(&mut tx, party_id, &req.take_quest_id, &req.to_user_id).await? {
        return Err(AppError::invalid("take_quest_id", "not_theirs"));
    }
    let id = new_id();
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO swaps (id, party_id, from_user, to_user, give_quest_id, take_quest_id, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'pending', ?)",
        id,
        party_id,
        user.id,
        req.to_user_id,
        req.give_quest_id,
        req.take_quest_id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let swap = swap_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![req.to_user_id],
        push::Kind::Party,
        ("swap_id", id),
    );
    Ok((StatusCode::CREATED, axum::Json(swap)))
}

/// A pending swap of the party in which the caller has `role` (`from_user` or `to_user`).
async fn pending_swap(
    db: &mut SqliteConnection,
    party_id: &str,
    swap_id: &str,
    user_id: &str,
    offerer: bool,
) -> AppResult<(String, String, String, String)> {
    let s = sqlx::query!(
        "SELECT from_user, to_user, give_quest_id, take_quest_id, status FROM swaps WHERE id = ? AND party_id = ?",
        swap_id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let mine = if offerer { &s.from_user } else { &s.to_user };
    if mine != user_id {
        return Err(AppError::forbidden());
    }
    if s.status != "pending" {
        return Err(AppError::conflict("swap_closed"));
    }
    Ok((s.from_user, s.to_user, s.give_quest_id, s.take_quest_id))
}

async fn close_swap(db: &mut SqliteConnection, swap_id: &str, status: &str) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE swaps SET status = ?, decided_at = ? WHERE id = ?",
        status,
        now,
        swap_id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Hands an open quest over from one member to another (assignment and claim).
async fn hand_over(
    db: &mut SqliteConnection,
    quest_id: &str,
    from: &str,
    to: &str,
) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE quests SET assignee_id = CASE WHEN assignee_id = ?1 THEN ?2 ELSE assignee_id END,
                           accepted_by = ?2, updated_at = ?3
         WHERE id = ?4",
        from,
        to,
        now,
        quest_id
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn accept_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Swaps)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (from, to, give, take) = pending_swap(&mut tx, party_id, &swap_id, &user.id, false).await?;
    if !belongs_to(&mut tx, party_id, &give, &from).await?
        || !belongs_to(&mut tx, party_id, &take, &to).await?
    {
        close_swap(&mut tx, &swap_id, "withdrawn").await?;
        tx.commit().await?;
        return Err(AppError::conflict("swap_outdated"));
    }
    hand_over(&mut tx, &give, &from, &to).await?;
    hand_over(&mut tx, &take, &to, &from).await?;
    close_swap(&mut tx, &swap_id, "accepted").await?;
    let swap = swap_json(&mut tx, party_id, &swap_id).await?;
    let activity = activity::add(
        &mut tx,
        party_id, Some(&to),
        "quest_swapped",
        None,
        json!({ "with_user_id": from, "gave": swap["take"]["title"], "got": swap["give"]["title"] }))
    .await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![from],
        push::Kind::Party,
        ("activity_id", activity),
    );
    Ok(axum::Json(swap))
}

pub async fn decline_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Swaps)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    pending_swap(&mut tx, party_id, &swap_id, &user.id, false).await?;
    close_swap(&mut tx, &swap_id, "declined").await?;
    let swap = swap_json(&mut tx, party_id, &swap_id).await?;
    tx.commit().await?;
    Ok(axum::Json(swap))
}

pub async fn withdraw_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party_with(Feature::Swaps)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    pending_swap(&mut tx, party_id, &swap_id, &user.id, true).await?;
    close_swap(&mut tx, &swap_id, "withdrawn").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
