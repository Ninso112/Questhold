// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Duels: two members stake gold on who earns more XP.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use jiff::{SignedDuration, Timestamp};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState, activity,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    features::Feature,
    game, new_id, push,
    rewards::{earn, spend},
    time,
};

/// A member's quest XP in `[from, to)`.
async fn duel_xp(db: &mut SqliteConnection, user_id: &str, from: &str, to: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount), 0) AS "xp!: i64" FROM xp_awards
           WHERE user_id = ? AND quest_id IS NOT NULL AND created_at >= ? AND created_at < ?"#,
        user_id,
        from,
        to
    )
    .fetch_one(db)
    .await?)
}

pub(super) async fn duel_json(
    db: &mut SqliteConnection,
    party_id: &str,
    id: &str,
) -> AppResult<Value> {
    let d = sqlx::query!(
        "SELECT id, challenger_id, opponent_id, stake, days, status, starts_at, ends_at, winner_id
         FROM duels WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let (mut a, mut b) = (0, 0);
    if let (Some(from), Some(to)) = (&d.starts_at, &d.ends_at) {
        let to = to.clone().min(time::now_str());
        a = duel_xp(db, &d.challenger_id, from, &to).await?;
        b = duel_xp(db, &d.opponent_id, from, &to).await?;
    }
    Ok(json!({
        "id": d.id, "challenger_id": d.challenger_id, "opponent_id": d.opponent_id, "stake": d.stake,
        "days": d.days, "status": d.status, "starts_at": d.starts_at, "ends_at": d.ends_at,
        "challenger_xp": a, "opponent_xp": b, "winner_id": d.winner_id,
    }))
}

#[derive(Deserialize)]
pub(super) struct Challenge {
    opponent_id: String,
    stake: i64,
    days: i64,
}

/// `POST /party/duels`
pub(super) async fn challenge(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<Challenge>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Duels)?;
    if !(0..=game::MAX_STAKE).contains(&req.stake) {
        return Err(AppError::invalid("stake", "out_of_range"));
    }
    if !(1..=7).contains(&req.days) {
        return Err(AppError::invalid("days", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let opponent = sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = ? AND party_id = ? AND id != ?",
        req.opponent_id,
        party_id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if opponent.is_none() {
        return Err(AppError::invalid("opponent_id", "not_a_member"));
    }
    let running = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM duels WHERE status != 'ended'
           AND ((challenger_id = ?1 AND opponent_id = ?2) OR (challenger_id = ?2 AND opponent_id = ?1))"#,
        user.id,
        req.opponent_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if running > 0 {
        return Err(AppError::conflict("duel_running"));
    }
    let gold = sqlx::query_scalar!("SELECT gold FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *tx)
        .await?;
    if gold < req.stake {
        return Err(AppError::conflict("not_enough_gold"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO duels (id, party_id, challenger_id, opponent_id, stake, days, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'open', ?)",
        id,
        party_id,
        user.id,
        req.opponent_id,
        req.stake,
        req.days,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = duel_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![req.opponent_id],
        push::Kind::Party,
        ("duel_id", id),
    );
    Ok((StatusCode::CREATED, axum::Json(body)))
}

/// An open duel of the party where `user_id` has the given role.
async fn open_duel(
    db: &mut SqliteConnection,
    party_id: &str,
    id: &str,
    user_id: &str,
    opponent: bool,
) -> AppResult<(String, String, i64, i64)> {
    let d = sqlx::query!(
        "SELECT challenger_id, opponent_id, stake, days FROM duels WHERE id = ? AND party_id = ? AND status = 'open'",
        id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .filter(|d| (if opponent { &d.opponent_id } else { &d.challenger_id }) == user_id)
    .ok_or_else(AppError::not_found)?;
    Ok((d.challenger_id, d.opponent_id, d.stake, d.days))
}

/// `POST /party/duels/{id}/accept`
pub(super) async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Duels)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (challenger, opponent, stake, days) =
        open_duel(&mut tx, party_id, &id, &user.id, true).await?;
    spend(&mut tx, &opponent, stake).await?;
    spend(&mut tx, &challenger, stake).await?;
    let now = time::now();
    let (starts, ends) = (
        time::fmt(now),
        time::fmt(now + SignedDuration::from_hours(24 * days)),
    );
    sqlx::query!(
        "UPDATE duels SET status = 'running', starts_at = ?, ends_at = ? WHERE id = ?",
        starts,
        ends,
        id
    )
    .execute(&mut *tx)
    .await?;
    let data = json!({ "duel_id": id, "opponent_id": opponent, "stake": stake, "ends_at": ends });
    activity::add(
        &mut tx,
        party_id,
        Some(&challenger),
        "duel_started",
        None,
        data,
    )
    .await?;
    let body = duel_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(&state, vec![challenger], push::Kind::Party, ("duel_id", id));
    Ok(axum::Json(body))
}

/// `POST /party/duels/{id}/decline`
pub(super) async fn decline(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    drop_open(&state, &user, &id, true).await
}

/// `DELETE /party/duels/{id}`
pub(super) async fn withdraw(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    drop_open(&state, &user, &id, false).await
}

async fn drop_open(
    state: &AppState,
    user: &AuthUser,
    id: &str,
    opponent: bool,
) -> AppResult<StatusCode> {
    let party_id = user.party_with(Feature::Duels)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_duel(&mut tx, party_id, id, &user.id, opponent).await?;
    sqlx::query!("DELETE FROM duels WHERE id = ?", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Scheduler: settles the duels whose time is up.
pub async fn settle_duels(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let at = time::fmt(now);
    let due = sqlx::query!(
        r#"SELECT id, party_id, challenger_id, opponent_id, stake, starts_at AS "starts_at!", ends_at AS "ends_at!"
           FROM duels d WHERE status = 'running' AND ends_at <= ?
             -- Duels wait while the party plays without them (ADR 0019).
             AND NOT EXISTS (SELECT 1 FROM party_features_off o WHERE o.party_id = d.party_id AND o.feature = 'duels')"#,
        at
    )
    .fetch_all(&state.db)
    .await?;
    for d in &due {
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        let a = duel_xp(&mut tx, &d.challenger_id, &d.starts_at, &d.ends_at).await?;
        let b = duel_xp(&mut tx, &d.opponent_id, &d.starts_at, &d.ends_at).await?;
        let (winner, loser) = match a.cmp(&b) {
            std::cmp::Ordering::Greater => (Some(&d.challenger_id), Some(&d.opponent_id)),
            std::cmp::Ordering::Less => (Some(&d.opponent_id), Some(&d.challenger_id)),
            std::cmp::Ordering::Equal => (None, None),
        };
        match winner {
            Some(w) => earn(&mut tx, w, 2 * d.stake).await?,
            None => {
                earn(&mut tx, &d.challenger_id, d.stake).await?;
                earn(&mut tx, &d.opponent_id, d.stake).await?;
            }
        }
        let done = sqlx::query!(
            "UPDATE duels SET status = 'ended', winner_id = ? WHERE id = ? AND status = 'running'",
            winner,
            d.id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if done == 0 {
            continue; // settled meanwhile; the transaction is dropped
        }
        let data =
            json!({ "duel_id": d.id, "winner_id": winner, "loser_id": loser, "pot": 2 * d.stake });
        let activity = activity::add(&mut tx, &d.party_id, None, "duel_ended", None, data).await?;
        tx.commit().await?;
        let both = vec![d.challenger_id.clone(), d.opponent_id.clone()];
        push::notify(state, both, push::Kind::Party, ("activity_id", activity));
    }
    Ok(due.len())
}
