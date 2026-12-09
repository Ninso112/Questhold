// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The member's pet: adopting, naming, feeding, and its mood and stage.

use axum::{extract::State, response::IntoResponse};
use serde::Deserialize;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    features::Feature,
    game, me,
    rewards::spend,
    time,
};

#[derive(Deserialize)]
pub struct PetInput {
    species: String,
    name: String,
}

/// `PUT /me/pet`: adopts a pet, or renames it. The species is fixed once adopted (audit B5).
pub async fn adopt(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PetInput>,
) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Pets)?;
    if !game::PET_SPECIES.contains(&req.species.as_str()) {
        return Err(AppError::invalid("species", "unknown"));
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 30 {
        return Err(AppError::invalid("name", "invalid_length"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let species = sqlx::query_scalar!("SELECT species FROM pets WHERE user_id = ?", user.id)
        .fetch_optional(&mut *tx)
        .await?;
    if species.is_some_and(|s| s != req.species) {
        return Err(AppError::conflict("pet_species_fixed"));
    }
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO pets (user_id, species, name, adopted_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id) DO UPDATE SET name = ?3",
        user.id,
        req.species,
        name,
        now
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// `POST /me/pet/feed`: two more days of good mood, at most a week ahead.
pub async fn feed(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Pets)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let fed_until = sqlx::query_scalar!("SELECT fed_until FROM pets WHERE user_id = ?", user.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(AppError::not_found)?;
    let now = time::now();
    let from = fed_until
        .and_then(|f| f.parse::<jiff::Timestamp>().ok())
        .filter(|f| *f > now)
        .unwrap_or(now);
    let until = from + jiff::SignedDuration::from_hours(48);
    if until > now + jiff::SignedDuration::from_hours(24 * 7) {
        return Err(AppError::conflict("pet_full"));
    }
    let cost = crate::perks::price(&mut tx, &user, game::PET_FOOD_PRICE).await?;
    spend(&mut tx, &user.id, cost).await?;
    let until = time::fmt(until);
    sqlx::query!(
        "UPDATE pets SET fed_until = ? WHERE user_id = ?",
        until,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}
