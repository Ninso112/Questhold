// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Streak shields: bought, one free a week from level 10, used up by the nightly guard.

use axum::{extract::State, response::IntoResponse};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use sqlx::SqliteConnection;

use super::iso_week;
use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult},
    features::Feature,
    game, hero, me,
    rewards::spend,
    time,
};

/// Whether the member has not used their free shield in `week` yet.
async fn free_shield_unused(
    db: &mut SqliteConnection,
    user_id: &str,
    week: &str,
) -> AppResult<bool> {
    let days = sqlx::query_scalar!(
        "SELECT day FROM shield_uses WHERE user_id = ? AND kind = 'free'",
        user_id
    )
    .fetch_all(db)
    .await?;
    Ok(!days
        .iter()
        .filter_map(|d| d.parse::<Date>().ok())
        .any(|d| iso_week(d) == week))
}

/// For `/me`: the free shield of the current week is still there.
pub async fn free_shield_available(
    db: &mut SqliteConnection,
    user_id: &str,
    tz_name: &str,
) -> AppResult<bool> {
    let tz = TimeZone::get(tz_name).unwrap_or(TimeZone::UTC);
    let week = iso_week(time::now().to_zoned_datetime(tz).date());
    free_shield_unused(db, user_id, &week).await
}

/// `POST /me/shields`: buys a streak shield.
pub async fn buy_shield(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    user.features.require(Feature::Gold)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let held = sqlx::query_scalar!("SELECT shields FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *tx)
        .await?;
    if held >= game::MAX_SHIELDS {
        return Err(AppError::conflict("too_many_shields"));
    }
    let cost = crate::perks::price(&mut tx, &user, game::SHIELD_PRICE).await?;
    spend(&mut tx, &user.id, cost).await?;
    sqlx::query!(
        "UPDATE users SET shields = shields + 1 WHERE id = ?",
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// After each party-local midnight: covers yesterday with a shield for every member whose day
/// streak would otherwise break. Runs once per party and day (`parties.streak_day`).
pub async fn guard_streaks(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let parties = sqlx::query!("SELECT id, time_zone, streak_day FROM parties")
        .fetch_all(&state.db)
        .await?;
    let mut used = 0;
    for p in parties {
        let tz = TimeZone::get(&p.time_zone).unwrap_or(TimeZone::UTC);
        let today = now.to_zoned_datetime(tz.clone()).date();
        let (Ok(yesterday), Ok(before)) = (
            today.yesterday(),
            today.yesterday().and_then(|d| d.yesterday()),
        ) else {
            continue;
        };
        let day = yesterday.to_string();
        if p.streak_day.as_deref() >= Some(day.as_str()) {
            continue;
        }
        let since = time::day_start(before, &tz);
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        let members = sqlx::query!("SELECT id, xp, shields FROM users WHERE party_id = ?", p.id)
            .fetch_all(&mut *tx)
            .await?;
        for m in members {
            // Only yesterday and the day before matter here.
            let deeds = hero::deeds_since(&mut tx, &m.id, &p.id, &since).await?;
            let days = hero::streak_days(&mut tx, &m.id, &deeds, &tz).await?;
            if days.contains(&yesterday) || !days.contains(&before) {
                continue;
            }
            let kind = if game::level_for_xp(m.xp) >= game::FREE_SHIELD_LEVEL
                && free_shield_unused(&mut tx, &m.id, &iso_week(yesterday)).await?
            {
                "free"
            } else if m.shields > 0 {
                sqlx::query!("UPDATE users SET shields = shields - 1 WHERE id = ?", m.id)
                    .execute(&mut *tx)
                    .await?;
                "bought"
            } else {
                continue;
            };
            sqlx::query!(
                "INSERT OR IGNORE INTO shield_uses (user_id, day, kind) VALUES (?, ?, ?)",
                m.id,
                day,
                kind
            )
            .execute(&mut *tx)
            .await?;
            used += 1;
        }
        sqlx::query!("UPDATE parties SET streak_day = ? WHERE id = ?", day, p.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(used)
}
