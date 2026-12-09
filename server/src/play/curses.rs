// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cursed quests: unclaimed for too long, they pay more and get a darker story.

use jiff::Timestamp;
use serde_json::json;

use crate::{
    AppState, activity,
    error::AppResult,
    features::{self, Feature},
    game, story, time,
};

/// Curses quests nobody has claimed for [`game::CURSE_DAYS`] days and has their story retold.
pub async fn curse_due(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let cutoff = time::fmt(now - jiff::SignedDuration::from_hours(24 * game::CURSE_DAYS));
    let at = time::fmt(now);
    let parties = sqlx::query!("SELECT id, time_zone FROM parties")
        .fetch_all(&state.db)
        .await?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let mut cursed = Vec::new();
    for p in parties {
        let on = features::load(&mut tx, &p.id).await?;
        if !on.on(Feature::Curses) {
            continue;
        }
        // Buildings belong to the adventure; without it the watchtower stands idle.
        let watchtower = i64::from(on.on(Feature::Adventure));
        // Rest days are dates in the party's time zone.
        let today = crate::series::local_date(now, &p.time_zone).to_string();
        cursed.extend(sqlx::query!(
        "UPDATE quests SET cursed_at = ?, story_status = 'pending', story_rev = story_rev + 1
         WHERE party_id = ? AND status = 'open' AND accepted_by IS NULL AND cursed_at IS NULL
           -- A watchtower holds the curse off a day per level (ADR 0017).
           -- Counted from the due date, or from creation without one (audit B4).
           AND COALESCE(due_at, created_at) <= strftime('%Y-%m-%dT%H:%M:%SZ', ?, '-' || ((SELECT COALESCE(MAX(b.level), 0)
               FROM buildings b WHERE b.party_id = quests.party_id AND b.key = 'watchtower') * ?) || ' days')
           -- Nobody curses the chores of someone resting (ADR 0016).
           AND NOT EXISTS (SELECT 1 FROM rests r WHERE r.user_id = quests.assignee_id
                           AND r.from_date <= ? AND r.until_date >= ?)
         RETURNING id, party_id, title",
        at,
        p.id,
        cutoff,
        watchtower,
        today,
        today
    )
    .fetch_all(&mut *tx)
    .await?);
    }
    for q in &cursed {
        let data = json!({ "title": q.title });
        activity::add_at(
            &mut tx,
            &at,
            &q.party_id,
            None,
            "quest_cursed",
            Some(&q.id),
            data,
        )
        .await?;
    }
    tx.commit().await?;
    for q in &cursed {
        story::spawn(state, q.id.clone());
    }
    Ok(cursed.len())
}
