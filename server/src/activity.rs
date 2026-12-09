// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Writing the party feed: every entry goes through here.

use serde_json::Value;
use sqlx::SqliteConnection;

use crate::{error::AppResult, new_id, time};

/// Adds a feed entry now; `actor` is `None` for the game itself (seasons, duels, curses).
pub async fn add(
    conn: &mut SqliteConnection,
    party_id: &str,
    actor: Option<&str>,
    kind: &str,
    quest_id: Option<&str>,
    data: Value,
) -> AppResult<String> {
    add_at(
        conn,
        &time::now_str(),
        party_id,
        actor,
        kind,
        quest_id,
        data,
    )
    .await
}

/// Adds a feed entry dated `at`, for scheduler jobs that run for a given moment.
pub async fn add_at(
    conn: &mut SqliteConnection,
    at: &str,
    party_id: &str,
    actor: Option<&str>,
    kind: &str,
    quest_id: Option<&str>,
    data: Value,
) -> AppResult<String> {
    let (id, data) = (new_id(), data.to_string());
    sqlx::query!(
        "INSERT INTO activities (id, party_id, actor_id, type, quest_id, data, created_at) VALUES (?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        actor,
        kind,
        quest_id,
        data,
        at
    )
    .execute(conn)
    .await?;
    Ok(id)
}
