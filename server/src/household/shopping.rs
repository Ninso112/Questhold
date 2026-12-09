// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The shopping list, with a small reward for each first check.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use jiff::Timestamp;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    auth::AuthUser,
    award,
    error::{AppError, AppResult, Json},
    features::Feature,
    game, new_id, time,
};

use super::*;

async fn shopping_item(conn: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    let i = sqlx::query!(
        "SELECT id, name, added_by, checked_by, checked_at, created_at FROM shopping_items
         WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok(json!({
        "id": i.id, "name": i.name, "added_by": i.added_by, "checked_by": i.checked_by,
        "checked_at": i.checked_at, "created_at": i.created_at,
    }))
}

pub(super) async fn list_shopping(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Shopping)?;
    let items: Vec<Value> = sqlx::query!(
        "SELECT id, name, added_by, checked_by, checked_at, created_at FROM shopping_items
         WHERE party_id = ? ORDER BY checked_at IS NOT NULL, created_at, id",
        party_id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|i| {
        json!({
            "id": i.id, "name": i.name, "added_by": i.added_by, "checked_by": i.checked_by,
            "checked_at": i.checked_at, "created_at": i.created_at,
        })
    })
    .collect();
    Ok(axum::Json(json!({ "items": items })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShoppingInput {
    name: String,
}

pub(super) async fn add_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ShoppingInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Shopping)?;
    let name = text("name", &req.name, 80)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM shopping_items WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_SHOPPING {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO shopping_items (id, party_id, name, added_by, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        name,
        user.id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let item = shopping_item(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(item)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct ShoppingCheck {
    checked: bool,
}

pub(super) async fn check_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ShoppingCheck>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Shopping)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let item = sqlx::query!(
        r#"SELECT rewarded AS "rewarded: bool", checked_at FROM shopping_items WHERE id = ? AND party_id = ?"#,
        id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    let now = time::now_str();
    if req.checked && item.checked_at.is_none() {
        sqlx::query!(
            "UPDATE shopping_items SET checked_by = ?, checked_at = ?, rewarded = 1 WHERE id = ?",
            user.id,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if !item.rewarded {
            errand(&mut tx, party_id, &user.id, &now).await?;
        }
    } else if !req.checked {
        sqlx::query!(
            "UPDATE shopping_items SET checked_by = NULL, checked_at = NULL WHERE id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    let body = shopping_item(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

/// The small XP and gold of an errand, within the daily cap.
async fn errand(
    conn: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    now: &str,
) -> AppResult<()> {
    // The cap counts the party's local day, like streaks and the chronicle.
    let tz = crate::party::time_zone(&mut *conn, party_id).await?;
    let date = now
        .parse::<Timestamp>()
        .map_err(|_| AppError::internal())?
        .to_zoned_datetime(tz.clone())
        .date();
    let (from, to) = time::day_bounds(date, &tz).ok_or_else(AppError::internal)?;
    let today = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount), 0) AS "xp!: i64" FROM xp_awards
           WHERE user_id = ? AND reason = 'errand' AND created_at >= ? AND created_at < ?"#,
        user_id,
        from,
        to
    )
    .fetch_one(&mut *conn)
    .await?;
    if today >= game::ERRAND_XP_PER_DAY {
        return Ok(());
    }
    let award = award::Award {
        user_id,
        quest_id: None,
        reason: "errand",
        xp: game::ERRAND_XP,
        gold: game::ERRAND_GOLD,
    };
    award::give(conn, party_id, award, now).await?;
    Ok(())
}

pub(super) async fn delete_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party_with(Feature::Shopping)?;
    let done = sqlx::query!(
        "DELETE FROM shopping_items WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

pub(super) async fn clear_shopping(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<StatusCode> {
    let party_id = user.party_with(Feature::Shopping)?;
    sqlx::query!(
        "DELETE FROM shopping_items WHERE party_id = ? AND checked_at IS NOT NULL",
        party_id
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}
