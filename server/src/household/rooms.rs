// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rooms and when each was last cleaned.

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
    error::{AppError, AppResult, Json},
    features::Feature,
    new_id, time,
};

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RoomInput {
    name: String,
    emoji: String,
}

pub(super) fn room_state(days: i64) -> &'static str {
    match days {
        ..=2 => "tidy",
        3..=6 => "dusty",
        7..=13 => "overgrown",
        _ => "wild",
    }
}

async fn rooms(
    conn: &mut SqliteConnection,
    party_id: &str,
    only: Option<&str>,
) -> AppResult<Vec<Value>> {
    let rows = sqlx::query!(
        r#"SELECT r.id, r.name, r.emoji, r.created_at,
                  (SELECT MAX(c.completed_at) FROM quests q JOIN quest_completions c ON c.quest_id = q.id
                   WHERE q.room_id = r.id) AS "last_done_at?: String"
           FROM rooms r WHERE r.party_id = ?1 AND (?2 IS NULL OR r.id = ?2)
           ORDER BY r.name COLLATE NOCASE, r.id"#,
        party_id,
        only
    )
    .fetch_all(conn)
    .await?;
    let now = time::now();
    Ok(rows
        .into_iter()
        .map(|r| {
            let since = r.last_done_at.as_deref().unwrap_or(&r.created_at);
            let days = since
                .parse::<Timestamp>()
                .map_or(0, |t| (now - t).as_hours() / 24);
            json!({
                "id": r.id, "name": r.name, "emoji": r.emoji, "last_done_at": r.last_done_at,
                "state": room_state(days),
            })
        })
        .collect())
}

pub(super) async fn list_rooms(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Rooms)?;
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(
        json!({ "items": rooms(&mut conn, party_id, None).await? }),
    ))
}

fn room_input(req: &RoomInput) -> AppResult<(String, String)> {
    Ok((text("name", &req.name, 40)?, text("emoji", &req.emoji, 16)?))
}

pub(super) async fn create_room(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<RoomInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Rooms)?;
    let (name, emoji) = room_input(&req)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM rooms WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_ROOMS {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO rooms (id, party_id, name, emoji, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        name,
        emoji,
        now
    )
    .execute(&mut *tx)
    .await?;
    let room = rooms(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(room)))
}

pub(super) async fn update_room(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<RoomInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Rooms)?;
    let (name, emoji) = room_input(&req)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let done = sqlx::query!(
        "UPDATE rooms SET name = ?, emoji = ? WHERE id = ? AND party_id = ?",
        name,
        emoji,
        id,
        party_id
    )
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    let room = rooms(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok(axum::Json(room))
}

pub(super) async fn delete_room(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party_with(Feature::Rooms)?;
    let done = sqlx::query!(
        "DELETE FROM rooms WHERE id = ? AND party_id = ?",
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
