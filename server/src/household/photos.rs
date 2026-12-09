// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Proof photos: one per open quest, a bonus for the completer.

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
    time,
};

use super::*;

pub(super) async fn get_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let p = sqlx::query!(
        "SELECT p.image, p.content_type FROM quest_photos p JOIN quests q ON q.id = p.quest_id
         WHERE p.quest_id = ? AND q.party_id = ?",
        quest_id,
        party_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, p.content_type),
            (header::CACHE_CONTROL, "private, no-cache".to_owned()),
        ],
        p.image,
    ))
}

pub(super) async fn put_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let (kind, image) = crate::upload::picture(&state, &user.id, &headers, &body, MAX_PHOTO)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_tz(&mut tx, party_id, &quest_id).await?;
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO quest_photos (quest_id, user_id, image, content_type, created_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (quest_id) DO UPDATE SET user_id = excluded.user_id, image = excluded.image,
             content_type = excluded.content_type, created_at = excluded.created_at",
        quest_id,
        user.id,
        image,
        kind,
        now
    )
    .execute(&mut *tx)
    .await?;
    let quest = crate::quests::load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

pub(super) async fn delete_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_tz(&mut tx, party_id, &quest_id).await?;
    sqlx::query!("DELETE FROM quest_photos WHERE quest_id = ?", quest_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}
