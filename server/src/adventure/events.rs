// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Rare events that bless the party for a while.

use jiff::{SignedDuration, Timestamp};
use serde_json::json;
use sqlx::SqliteConnection;

use crate::{AppState, activity, error::AppResult, game, new_id, push, time};

/// The party's event running at `at`, if any: (kind, starts_at, ends_at).
pub async fn active_event(
    db: &mut SqliteConnection,
    party_id: &str,
    at: &str,
) -> AppResult<Option<(String, String, String)>> {
    Ok(sqlx::query!(
        "SELECT kind, starts_at, ends_at FROM events WHERE party_id = ? AND starts_at <= ? AND ends_at > ?
         ORDER BY starts_at DESC LIMIT 1",
        party_id,
        at,
        at
    )
    .fetch_optional(db)
    .await?
    .map(|e| (e.kind, e.starts_at, e.ends_at)))
}

/// Starts an event in the party; returns its feed entry.
pub async fn start_event(
    db: &mut SqliteConnection,
    party_id: &str,
    kind: &str,
    now: Timestamp,
) -> AppResult<String> {
    let minutes = game::EVENTS
        .iter()
        .find(|(k, _)| *k == kind)
        .map_or(60, |(_, m)| *m);
    let (id, starts) = (new_id(), time::fmt(now));
    let ends = time::fmt(now + SignedDuration::from_mins(minutes));
    sqlx::query!(
        "INSERT INTO events (id, party_id, kind, starts_at, ends_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        kind,
        starts,
        ends
    )
    .execute(&mut *db)
    .await?;
    activity::add(
        db,
        party_id,
        None,
        "event_started",
        None,
        json!({ "kind": kind, "ends_at": ends }),
    )
    .await
}

/// Scheduler: now and then a party without an event gets one.
pub async fn run_events(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let at = time::fmt(now);
    let active_since = time::fmt(now - jiff::SignedDuration::from_hours(24 * game::ACTIVE_DAYS));
    let parties = sqlx::query_scalar!(
        "SELECT id FROM parties p WHERE NOT EXISTS
           (SELECT 1 FROM events e WHERE e.party_id = p.id AND e.ends_at > ?)
           -- Someone opened the app in the last 30 days (tokens refresh every 15 minutes).
           AND EXISTS (SELECT 1 FROM refresh_tokens r JOIN users u ON u.id = r.user_id
                       WHERE u.party_id = p.id AND r.created_at >= ?)
           AND NOT EXISTS (SELECT 1 FROM party_features_off o WHERE o.party_id = p.id AND o.feature = 'adventure')",
        at,
        active_since
    )
    .fetch_all(&state.db)
    .await?;
    let mut started = 0;
    for party_id in parties {
        if rand::random_range(0..game::EVENT_ODDS) != 0 {
            continue;
        }
        let kind = game::EVENTS[rand::random_range(0..game::EVENTS.len())].0;
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        let activity = start_event(&mut tx, &party_id, kind, now).await?;
        tx.commit().await?;
        let everyone = push::members_except(state, &party_id, "").await?;
        push::notify(
            state,
            everyone,
            push::Kind::Party,
            ("activity_id", activity),
        );
        started += 1;
    }
    Ok(started)
}
