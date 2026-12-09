// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rest days: no streak loss and no curses while a member rests.

use axum::{extract::State, response::IntoResponse};
use jiff::{civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    me, new_id, time,
};

use super::*;

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct RestInput {
    from: String,
    until: String,
}

async fn user_today(conn: &mut SqliteConnection, user_id: &str) -> AppResult<Date> {
    let tz = sqlx::query_scalar!(
        "SELECT p.time_zone FROM users u JOIN parties p ON p.id = u.party_id WHERE u.id = ?",
        user_id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(AppError::no_party)?;
    let tz = TimeZone::get(&tz).unwrap_or(TimeZone::UTC);
    Ok(time::now().to_zoned_datetime(tz).date())
}

/// The current or next rest of a user, as `{from, until}`.
pub async fn current_rest(conn: &mut SqliteConnection, user_id: &str) -> AppResult<Value> {
    let Ok(today) = user_today(conn, user_id).await else {
        return Ok(Value::Null);
    };
    let today = today.to_string();
    Ok(sqlx::query!(
        "SELECT from_date, until_date FROM rests WHERE user_id = ? AND until_date >= ?
         ORDER BY from_date LIMIT 1",
        user_id,
        today
    )
    .fetch_optional(conn)
    .await?
    .map_or(
        Value::Null,
        |r| json!({ "from": r.from_date, "until": r.until_date }),
    ))
}

/// All rest days of a user up to `until`, for the day streak.
pub async fn rest_days(
    conn: &mut SqliteConnection,
    user_id: &str,
    until: Date,
) -> AppResult<Vec<Date>> {
    let rows = sqlx::query!(
        "SELECT from_date, until_date FROM rests WHERE user_id = ?",
        user_id
    )
    .fetch_all(conn)
    .await?;
    let mut days = Vec::new();
    for r in rows {
        let (Ok(mut day), Ok(end)) = (r.from_date.parse::<Date>(), r.until_date.parse::<Date>())
        else {
            continue;
        };
        while day <= end.min(until) {
            days.push(day);
            let Ok(next) = day.tomorrow() else { break };
            day = next;
        }
    }
    Ok(days)
}

pub(super) async fn set_rest(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<RestInput>,
) -> AppResult<impl IntoResponse> {
    user.party()?;
    let (from, until) = match (req.from.parse::<Date>(), req.until.parse::<Date>()) {
        (Ok(f), Ok(u)) if time::valid_date(&req.from) && time::valid_date(&req.until) => (f, u),
        _ => return Err(AppError::invalid("from", "invalid")),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let today = user_today(&mut tx, &user.id).await?;
    if from < today {
        return Err(AppError::invalid("from", "past"));
    }
    if until < from || (until - from).get_days() >= MAX_REST_DAYS {
        return Err(AppError::invalid("until", "invalid"));
    }
    // The new rest replaces any that has not ended yet; an ongoing one keeps its past days.
    let (today_s, yesterday) = (
        today.to_string(),
        today.yesterday().unwrap_or(today).to_string(),
    );
    sqlx::query!(
        "DELETE FROM rests WHERE user_id = ? AND from_date >= ?",
        user.id,
        today_s
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE rests SET until_date = ? WHERE user_id = ? AND until_date >= ?",
        yesterday,
        user.id,
        today_s
    )
    .execute(&mut *tx)
    .await?;
    let (id, now, from_s, until_s) = (
        new_id(),
        time::now_str(),
        from.to_string(),
        until.to_string(),
    );
    sqlx::query!(
        "INSERT INTO rests (id, user_id, from_date, until_date, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        user.id,
        from_s,
        until_s,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

pub(super) async fn end_rest(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if let Ok(today) = user_today(&mut tx, &user.id).await {
        let (today_s, yesterday) = (
            today.to_string(),
            today.yesterday().unwrap_or(today).to_string(),
        );
        sqlx::query!(
            "DELETE FROM rests WHERE user_id = ? AND from_date >= ?",
            user.id,
            today_s
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE rests SET until_date = ? WHERE user_id = ? AND until_date >= ?",
            yesterday,
            user.id,
            today_s
        )
        .execute(&mut *tx)
        .await?;
    }
    let body = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}
