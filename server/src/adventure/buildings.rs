// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Buildings members raise with gold; each level gives a lasting bonus.

use axum::{
    extract::{Path, State},
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState, activity,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    game,
    rewards::spend,
};

use super::*;

pub async fn building_level(
    db: &mut SqliteConnection,
    party_id: &str,
    key: &str,
) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "SELECT level FROM buildings WHERE party_id = ? AND key = ?",
        party_id,
        key
    )
    .fetch_optional(db)
    .await?
    .unwrap_or(0))
}

pub(super) async fn buildings_json(
    db: &mut SqliteConnection,
    party_id: &str,
) -> AppResult<Vec<Value>> {
    let mut out = vec![];
    for (key, max) in game::BUILDINGS {
        let (level, funds) = sqlx::query!(
            "SELECT level, funds FROM buildings WHERE party_id = ? AND key = ?",
            party_id,
            key
        )
        .fetch_optional(&mut *db)
        .await?
        .map_or((0, 0), |b| (b.level, b.funds));
        let next_cost = (level < max).then_some(game::BUILDING_COST * (level + 1));
        out.push(json!({ "key": key, "level": level, "max_level": max, "funds": funds, "next_cost": next_cost }));
    }
    Ok(out)
}

#[derive(Deserialize)]
pub(super) struct Donation {
    amount: i64,
}

/// `POST /party/buildings/{key}/donate`: only as much gold as the top level still needs is taken.
pub(super) async fn donate(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(req): Json<Donation>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Adventure)?;
    let max = game::BUILDINGS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, m)| *m)
        .ok_or_else(AppError::not_found)?;
    if !(1..=10_000).contains(&req.amount) {
        return Err(AppError::invalid("amount", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (mut level, mut funds) = sqlx::query!(
        "SELECT level, funds FROM buildings WHERE party_id = ? AND key = ?",
        party_id,
        key
    )
    .fetch_optional(&mut *tx)
    .await?
    .map_or((0, 0), |b| (b.level, b.funds));
    let needed: i64 = (level + 1..=max)
        .map(|l| game::BUILDING_COST * l)
        .sum::<i64>()
        - funds;
    if needed <= 0 {
        return Err(AppError::conflict("building_maxed"));
    }
    let amount = req.amount.min(needed);
    spend(&mut tx, &user.id, amount).await?;
    funds += amount;
    while level < max && funds >= game::BUILDING_COST * (level + 1) {
        level += 1;
        funds -= game::BUILDING_COST * level;
        let data = json!({ "key": key, "level": level });
        activity::add(
            &mut tx,
            party_id,
            Some(&user.id),
            "building_raised",
            None,
            data,
        )
        .await?;
    }
    sqlx::query!(
        "INSERT INTO buildings (party_id, key, level, funds) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (party_id, key) DO UPDATE SET level = ?3, funds = ?4",
        party_id,
        key,
        level,
        funds
    )
    .execute(&mut *tx)
    .await?;
    let body = adventure_json(&state, &mut tx, &user).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}
