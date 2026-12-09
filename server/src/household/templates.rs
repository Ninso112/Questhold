// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Quest templates of the party.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    game, new_id, time,
};

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct TemplateInput {
    title: String,
    description: Option<String>,
    difficulty: String,
    room_id: Option<String>,
    #[serde(default)]
    steps: Vec<String>,
}

async fn templates(
    conn: &mut SqliteConnection,
    party_id: &str,
    only: Option<&str>,
) -> AppResult<Vec<Value>> {
    Ok(sqlx::query!(
        "SELECT id, title, description, difficulty, room_id, steps, created_by, created_at
         FROM quest_templates WHERE party_id = ?1 AND (?2 IS NULL OR id = ?2)
         ORDER BY title COLLATE NOCASE, id",
        party_id,
        only
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|t| {
        let steps: Value = serde_json::from_str(&t.steps).unwrap_or_else(|_| json!([]));
        json!({
            "id": t.id, "title": t.title, "description": t.description, "difficulty": t.difficulty,
            "room_id": t.room_id, "steps": steps, "created_by": t.created_by, "created_at": t.created_at,
        })
    })
    .collect())
}

pub(super) async fn list_templates(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    let items = templates(&mut conn, party_id, None).await?;
    Ok(axum::Json(json!({ "items": items })))
}

pub(super) async fn create_template(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<TemplateInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let title = text("title", &req.title, MAX_TITLE)?;
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| text("description", d, 1000))
        .transpose()?;
    let difficulty = game::Difficulty::parse(&req.difficulty)
        .ok_or_else(|| AppError::invalid("difficulty", "invalid"))?
        .as_str();
    let steps = validate_steps(&req.steps)?;
    let steps_json = serde_json::to_string(&steps).expect("strings");
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    check_room(&mut tx, party_id, req.room_id.as_deref()).await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM quest_templates WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_TEMPLATES {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO quest_templates (id, party_id, title, description, difficulty, room_id, steps, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        title,
        description,
        difficulty,
        req.room_id,
        steps_json,
        user.id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = templates(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(body)))
}

pub(super) async fn delete_template(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let done = sqlx::query!(
        "DELETE FROM quest_templates WHERE id = ? AND party_id = ?",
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
