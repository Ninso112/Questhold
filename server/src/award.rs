// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Handing out XP and gold: the one place that changes a member's XP.

use serde_json::json;
use sqlx::SqliteConnection;

use crate::{
    activity,
    error::AppResult,
    features::{self, Feature},
    game, new_id,
};

/// What a member gets for a quest (`quest_id`) or an errand (`None`).
pub struct Award<'a> {
    pub user_id: &'a str,
    pub quest_id: Option<&'a str>,
    /// `completed`, `helped` or `errand`.
    pub reason: &'a str,
    pub xp: i64,
    pub gold: i64,
}

/// Adds the XP and gold (none in a party without gold), records the award and writes a level-up to the feed; returns whether
/// the member reached a new level.
pub async fn give(
    conn: &mut SqliteConnection,
    party_id: &str,
    award: Award<'_>,
    at: &str,
) -> AppResult<bool> {
    let Award {
        user_id,
        quest_id,
        reason,
        xp,
        mut gold,
    } = award;
    // A party without gold earns none (ADR 0019).
    if gold != 0 && !features::on(conn, party_id, Feature::Gold).await? {
        gold = 0;
    }
    let xp_before = sqlx::query_scalar!("SELECT xp FROM users WHERE id = ?", user_id)
        .fetch_one(&mut *conn)
        .await?;
    let xp_after = xp_before + xp;
    let (level_before, level_after) = (game::level_for_xp(xp_before), game::level_for_xp(xp_after));
    sqlx::query!(
        "UPDATE users SET xp = ?, gold = gold + ? WHERE id = ?",
        xp_after,
        gold,
        user_id
    )
    .execute(&mut *conn)
    .await?;
    let id = new_id();
    sqlx::query!(
        "INSERT INTO xp_awards (id, user_id, quest_id, reason, amount, level_before, level_after, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        user_id,
        quest_id,
        reason,
        xp,
        level_before,
        level_after,
        at
    )
    .execute(&mut *conn)
    .await?;
    if quest_id.is_some() {
        sqlx::query!("UPDATE parties SET xp = xp + ? WHERE id = ?", xp, party_id)
            .execute(&mut *conn)
            .await?;
    }
    let leveled = level_after > level_before;
    if leveled {
        let data = json!({ "level": level_after, "title_key": game::title_key(level_after) });
        activity::add(conn, party_id, Some(user_id), "level_up", quest_id, data).await?;
    }
    Ok(leveled)
}
