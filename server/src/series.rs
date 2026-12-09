// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Recurring quests. An active series always has exactly one open quest, its current occurrence:
//!
//! - Completing it creates the next occurrence right away (so clients know the next due date),
//!   copied from the completed one, story included: no AI request per occurrence. The streak grows.
//! - If it is still open when a later occurrence is due, the scheduler moves it to the latest due
//!   occurrence instead of piling up quests. The streak breaks. This also covers server downtime.

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use sqlx::{Sqlite, Transaction};

use crate::{AppState, error::AppResult, new_id, recurrence::Rule, time};

/// The party's local date at `now`.
pub fn local_date(now: Timestamp, tz_name: &str) -> Date {
    let tz = TimeZone::get(tz_name).unwrap_or(TimeZone::UTC);
    now.to_zoned_datetime(tz).date()
}

pub async fn create(
    tx: &mut Transaction<'_, Sqlite>,
    party_id: &str,
    rule: &Rule,
    start: &str,
) -> AppResult<String> {
    let (id, rrule, now) = (new_id(), rule.to_rrule(), time::now_str());
    sqlx::query!(
        "INSERT INTO quest_series (id, party_id, rrule, dtstart, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        rrule,
        start,
        now
    )
    .execute(&mut **tx)
    .await?;
    Ok(id)
}

/// After `quest_id` was completed: bumps the streak and creates the next occurrence.
/// Returns (new streak, id of the new quest if its story is still pending).
pub async fn on_completed(
    tx: &mut Transaction<'_, Sqlite>,
    quest_id: &str,
) -> AppResult<Option<(i64, Option<String>)>> {
    let Some(s) = sqlx::query!(
        r#"SELECT s.id AS "id!", s.rrule, s.dtstart, s.streak, q.due_date AS "due_date!", p.time_zone
           FROM quests q JOIN quest_series s ON s.id = q.series_id JOIN parties p ON p.id = q.party_id
           WHERE q.id = ? AND s.active = 1 AND q.due_date IS NOT NULL"#,
        quest_id
    )
    .fetch_optional(&mut **tx)
    .await?
    else {
        return Ok(None);
    };
    let streak = s.streak + 1;
    sqlx::query!(
        "UPDATE quest_series SET streak = ?, best_streak = MAX(best_streak, ?) WHERE id = ?",
        streak,
        streak,
        s.id
    )
    .execute(&mut **tx)
    .await?;
    let (Ok(rule), Ok(start), Ok(due)) = (
        Rule::parse(&s.rrule),
        s.dtstart.parse::<Date>(),
        s.due_date.parse::<Date>(),
    ) else {
        return Ok(Some((streak, None)));
    };
    // The next occurrence after this one, but not in the past (completed late).
    let today = local_date(Timestamp::now(), &s.time_zone);
    let mut next = rule.next_after(start, due);
    if next < today {
        next = rule.next_after(start, today.yesterday().expect("date in range"));
    }
    let (id, next, now) = (new_id(), next.to_string(), time::now_str());
    sqlx::query!(
        "INSERT INTO quests (id, party_id, series_id, created_by, title, description, difficulty, xp_reward,
                             assignee_id, due_date, due_time, due_at, status, story_status, story_title,
                             story_text, completion_story, story_locale, created_at, updated_at,
                             style_preset, category, room_id, window_start, window_end, window_days)
         SELECT ?, q.party_id, q.series_id, q.created_by, q.title, q.description, q.difficulty, q.xp_reward,
                q.assignee_id, ?, q.due_time, NULL, 'open',
                -- A cursed quest's dramatic story is not copied: the next one is told anew.
                CASE WHEN q.cursed_at IS NULL THEN q.story_status ELSE 'pending' END, q.story_title,
                q.story_text, q.completion_story, q.story_locale, ?, ?, q.style_preset, q.category,
                q.room_id, q.window_start, q.window_end, q.window_days
         FROM quests q WHERE q.id = ?",
        id,
        next,
        now,
        now,
        quest_id
    )
    .execute(&mut **tx)
    .await?;
    set_due_at(tx, &id, &s.time_zone).await?;
    crate::household::copy_steps(tx, quest_id, &id).await?;
    let pending = sqlx::query_scalar!("SELECT story_status FROM quests WHERE id = ?", id)
        .fetch_one(&mut **tx)
        .await?
        == "pending";
    Ok(Some((streak, pending.then_some(id))))
}

async fn set_due_at(tx: &mut Transaction<'_, Sqlite>, quest_id: &str, tz: &str) -> AppResult<()> {
    let q = sqlx::query!(
        "SELECT due_date, due_time FROM quests WHERE id = ?",
        quest_id
    )
    .fetch_one(&mut **tx)
    .await?;
    let due_at = q
        .due_date
        .as_deref()
        .and_then(|d| time::due_at(d, q.due_time.as_deref(), tz));
    sqlx::query!(
        "UPDATE quests SET due_at = ? WHERE id = ?",
        due_at,
        quest_id
    )
    .execute(&mut **tx)
    .await?;
    Ok(())
}

/// Moves open occurrences whose next occurrence is already due; returns how many moved.
pub async fn roll_forward(state: &AppState, now: Timestamp) -> AppResult<usize> {
    // ponytail: scans every open occurrence each tick; fine for household-sized servers.
    let open = sqlx::query!(
        r#"SELECT q.id, q.due_date AS "due_date!", s.id AS "series_id!", s.rrule, s.dtstart, p.time_zone
           FROM quests q JOIN quest_series s ON s.id = q.series_id JOIN parties p ON p.id = q.party_id
           WHERE q.status = 'open' AND s.active = 1 AND q.due_date IS NOT NULL"#
    )
    .fetch_all(&state.db)
    .await?;
    let mut moved = 0;
    for q in open {
        let (Ok(rule), Ok(start), Ok(due)) = (
            Rule::parse(&q.rrule),
            q.dtstart.parse::<Date>(),
            q.due_date.parse::<Date>(),
        ) else {
            continue;
        };
        let Some(latest) = rule.latest_until(start, due, local_date(now, &q.time_zone)) else {
            continue;
        };
        let (latest, stamp) = (latest.to_string(), time::fmt(now));
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        // Re-check inside the transaction: the quest may have been completed meanwhile.
        let updated = sqlx::query!(
            "UPDATE quests SET due_date = ?, accepted_by = NULL, updated_at = ?
             WHERE id = ? AND status = 'open' AND due_date = ?",
            latest,
            stamp,
            q.id,
            q.due_date
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if updated == 1 {
            set_due_at(&mut tx, &q.id, &q.time_zone).await?;
            sqlx::query!(
                "UPDATE quest_series SET streak = 0 WHERE id = ?",
                q.series_id
            )
            .execute(&mut *tx)
            .await?;
            moved += 1;
        }
        tx.commit().await?;
    }
    Ok(moved)
}
