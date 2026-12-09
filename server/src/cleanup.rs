// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Deletes rows nothing reads again (audit P4). Feed entries and awards stay: they are history.

use jiff::{SignedDuration, Timestamp};

use crate::{AppState, error::AppResult, time};

/// Runs the cleanup once a day, in the scheduler's tick at 04:00 UTC; returns the rows deleted.
pub async fn run_due(state: &AppState, now: Timestamp) -> AppResult<u64> {
    // ponytail: a tick that skips 04:00 skips the day; tomorrow cleans up the rest.
    if now.as_second().rem_euclid(86_400) / 60 != 4 * 60 {
        return Ok(0);
    }
    run(state, now).await
}

pub async fn run(state: &AppState, now: Timestamp) -> AppResult<u64> {
    let at = time::fmt(now);
    // A day back, so nothing still in use (a refresh retry, today's spin, a running event) goes.
    let day_ago = time::fmt(now - SignedDuration::from_hours(24));
    let two_days_ago = &time::fmt(now - SignedDuration::from_hours(48))[..10];
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut deleted = 0;
    // Rotated tokens stay until they expire: reusing one ends the session (theft detection).
    deleted += sqlx::query!(
        "DELETE FROM refresh_tokens WHERE expires_at < ? OR revoked_at < ?",
        at,
        day_ago
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    deleted += sqlx::query!(
        "DELETE FROM password_resets WHERE expires_at < ? OR used_at < ?",
        at,
        day_ago
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    deleted += sqlx::query!("DELETE FROM ai_usage WHERE day < ?", two_days_ago)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted += sqlx::query!("DELETE FROM wheel_spins WHERE day < ?", two_days_ago)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    deleted += sqlx::query!("DELETE FROM events WHERE ends_at < ?", day_ago)
        .execute(&mut *tx)
        .await?
        .rows_affected();
    tx.commit().await?;
    // Fresh table statistics, so period queries (season, orders) use the date indexes once the
    // history is long. 0x10000: check every table, not only those this connection has read.
    sqlx::query("PRAGMA optimize = 0x10002")
        .execute(&state.db)
        .await?;
    Ok(deleted)
}
