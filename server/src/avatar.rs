// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Profile pictures (ADR 0012): an uploaded photo, replaced in the background by a portrait the
//! image model paints from it, when one is configured. Served only within the party.

use axum::{
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
};
use serde::Deserialize;

use crate::{
    AppState,
    ai::image_type,
    auth::AuthUser,
    error::{AppError, AppResult, Query},
    me, story, time,
};

const MAX_UPLOAD: usize = 1024 * 1024;
const PORTRAITS_PER_DAY: i64 = 3;

/// `PUT /me/avatar`: a JPEG or PNG photo.
pub async fn upload(
    State(state): State<AppState>,
    user: AuthUser,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<impl IntoResponse> {
    if body.len() > MAX_UPLOAD {
        return Err(AppError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    let declared = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let kind = image_type(&body)
        .filter(|k| *k != "image/webp" && declared.starts_with(k))
        .ok_or_else(|| AppError::invalid("image", "not_jpeg_or_png"))?;
    let day = &time::now_str()[..10];
    // Decided before the write transaction: `story::reserve` opens its own, and SQLite has one
    // writer at a time, so reserving inside ours would wait for itself until busy_timeout.
    let painted_today = sqlx::query_scalar!(
        "SELECT portraits FROM avatars WHERE user_id = ? AND portrait_day = ?",
        user.id,
        day
    )
    .fetch_optional(&state.db)
    .await?
    .unwrap_or(0);
    let paint = state.ai.can_paint()
        && painted_today < PORTRAITS_PER_DAY
        && match user.party_id.as_deref() {
            Some(party) => story::reserve(&state, party).await?,
            None => false,
        };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let status = if paint { "painting" } else { "photo" };
    let now = time::now_str();
    let bytes = body.to_vec();
    let rev = sqlx::query_scalar!(
        "INSERT INTO avatars (user_id, image, content_type, rev, status, portrait_day, portraits, updated_at)
         VALUES (?1, ?2, ?3, 1, ?4, ?5, ?6, ?7)
         ON CONFLICT (user_id) DO UPDATE SET image = ?2, content_type = ?3, rev = rev + 1, status = ?4,
             portraits = CASE WHEN portrait_day = ?5 THEN portraits + ?6 ELSE ?6 END,
             portrait_day = ?5, updated_at = ?7
         RETURNING rev",
        user.id,
        bytes,
        kind,
        status,
        day,
        paint,
        now
    )
    .fetch_one(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    if paint {
        spawn_portrait(&state, user.id, rev);
    }
    Ok(axum::Json(me))
}

pub async fn remove(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    sqlx::query!("DELETE FROM avatars WHERE user_id = ?", user.id)
        .execute(&mut *tx)
        .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

#[derive(Deserialize)]
pub struct AvatarQuery {
    rev: Option<i64>,
}

/// `GET /users/{id}/avatar`: one's own picture or a party member's.
pub async fn get(
    State(state): State<AppState>,
    user: AuthUser,
    Path(user_id): Path<String>,
    Query(q): Query<AvatarQuery>,
) -> AppResult<impl IntoResponse> {
    let a = sqlx::query!(
        "SELECT a.image, a.content_type, a.rev FROM avatars a JOIN users u ON u.id = a.user_id
         WHERE a.user_id = ?1 AND (u.id = ?2 OR u.party_id = ?3)",
        user_id,
        user.id,
        user.party_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::not_found)?;
    // A request for the current revision may be cached for good; any other must ask again.
    let cache = if q.rev == Some(a.rev) {
        "private, max-age=31536000, immutable"
    } else {
        "private, no-cache"
    };
    Ok((
        [
            (header::CONTENT_TYPE, a.content_type),
            (header::CACHE_CONTROL, cache.to_owned()),
        ],
        a.image,
    ))
}

/// Paints the portrait for revision `rev` of a user's photo in the background.
fn spawn_portrait(state: &AppState, user_id: String, rev: i64) {
    let state = state.clone();
    tokio::spawn(async move {
        if let Err(e) = paint(&state, &user_id, rev).await {
            tracing::error!(user_id, error = ?e, "storing a portrait failed");
        }
    });
}

/// Restarts portraits left unfinished by a restart.
pub async fn resume(state: &AppState) -> Result<(), sqlx::Error> {
    let rows = sqlx::query!("SELECT user_id, rev FROM avatars WHERE status = 'painting'")
        .fetch_all(&state.db)
        .await?;
    for r in rows {
        spawn_portrait(state, r.user_id, r.rev);
    }
    Ok(())
}

async fn paint(state: &AppState, user_id: &str, rev: i64) -> AppResult<()> {
    let Some(photo) = sqlx::query!(
        "SELECT a.image, a.content_type, u.party_id FROM avatars a JOIN users u ON u.id = a.user_id
         WHERE a.user_id = ? AND a.rev = ? AND a.status = 'painting'",
        user_id,
        rev
    )
    .fetch_optional(&state.db)
    .await?
    else {
        return Ok(());
    };
    let look = match &photo.party_id {
        Some(party) => {
            let style = crate::style::party_style(state, party).await?.style;
            state
                .styles
                .presets
                .get(&style.preset_id)
                .and_then(|p| p.description.get("en"))
                .cloned()
                .unwrap_or_default()
        }
        None => String::new(),
    };
    let prompt = format!(
        "Paint a square portrait of the person in the reference photo as the hero of a cheerful \
         household quest game. Keep them recognisable: face shape, hair, skin tone, glasses and \
         facial hair as in the photo. Head and shoulders, friendly expression, colourful \
         illustrated look, simple background, no text, no logos, family-friendly. \
         Mood of the game world: {look}"
    );
    let (status, image, kind) = match state
        .ai
        .paint(&prompt, &photo.image, &photo.content_type)
        .await
    {
        Ok((image, kind)) => ("ready", image, kind.to_owned()),
        Err(e) => {
            tracing::warn!(user_id, error = %e, "painting a portrait failed; keeping the photo");
            ("photo", photo.image, photo.content_type)
        }
    };
    let now = time::now_str();
    // Only if no newer photo arrived meanwhile; the new revision lets clients refetch.
    sqlx::query!(
        "UPDATE avatars SET image = ?, content_type = ?, status = ?, rev = rev + 1, updated_at = ?
         WHERE user_id = ? AND rev = ? AND status = 'painting'",
        image,
        kind,
        status,
        now,
        user_id,
        rev
    )
    .execute(&state.db)
    .await?;
    Ok(())
}
