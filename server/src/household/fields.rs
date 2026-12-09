// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Steps, rooms and other household fields of a quest, and how a completion is shared.

use std::collections::{BTreeSet, HashMap};

use axum::{
    extract::{Path, State},
    response::IntoResponse,
};
use jiff::tz::TimeZone;
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    game, new_id, time,
};

use super::*;

/// The household fields of each quest's JSON, by quest id; `ids` is a JSON array of quest ids.
pub async fn quest_fields(
    conn: &mut SqliteConnection,
    ids: &str,
) -> AppResult<HashMap<String, serde_json::Map<String, Value>>> {
    let rows = sqlx::query!(
        r#"SELECT q.id, q.room_id, q.window_start, q.window_end, q.window_days, p.time_zone,
                  (SELECT b.id FROM quests b WHERE b.id = q.blocked_by AND b.status = 'open') AS "blocked_by?: String"
           FROM quests q JOIN parties p ON p.id = q.party_id
           WHERE q.id IN (SELECT value FROM json_each(?))"#,
        ids
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut steps: HashMap<String, Vec<Value>> = HashMap::new();
    for s in sqlx::query!(
        "SELECT quest_id, id, title, done_by, done_at FROM quest_steps
         WHERE quest_id IN (SELECT value FROM json_each(?)) ORDER BY quest_id, position",
        ids
    )
    .fetch_all(&mut *conn)
    .await?
    {
        steps.entry(s.quest_id).or_default().push(
            json!({ "id": s.id, "title": s.title, "done_by": s.done_by, "done_at": s.done_at }),
        );
    }
    let mut photos: HashMap<String, Value> = sqlx::query!(
        "SELECT quest_id, user_id, created_at FROM quest_photos
         WHERE quest_id IN (SELECT value FROM json_each(?))",
        ids
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|p| {
        (
            p.quest_id,
            json!({ "user_id": p.user_id, "created_at": p.created_at }),
        )
    })
    .collect();
    let now = time::now();
    Ok(rows
        .into_iter()
        .map(|q| {
            let tz = TimeZone::get(&q.time_zone).unwrap_or(TimeZone::UTC);
            let in_window = match (&q.window_start, &q.window_end, q.window_days) {
                (Some(s), Some(e), Some(d)) => in_window(s, e, d, &tz, now),
                _ => true,
            };
            let mut map = serde_json::Map::new();
            map.insert("room_id".into(), json!(q.room_id));
            map.insert("blocked_by".into(), json!(q.blocked_by));
            map.insert(
                "window".into(),
                window_json(
                    q.window_start.as_deref(),
                    q.window_end.as_deref(),
                    q.window_days,
                ),
            );
            map.insert("in_window".into(), json!(in_window));
            map.insert(
                "steps".into(),
                json!(steps.remove(&q.id).unwrap_or_default()),
            );
            map.insert("photo".into(), photos.remove(&q.id).unwrap_or(Value::Null));
            (q.id, map)
        })
        .collect())
}

/// 400 unless `room_id` is a room of the party.
pub async fn check_room(
    conn: &mut SqliteConnection,
    party_id: &str,
    room_id: Option<&str>,
) -> AppResult<()> {
    let Some(room) = room_id else { return Ok(()) };
    let found = sqlx::query_scalar!(
        "SELECT id FROM rooms WHERE id = ? AND party_id = ?",
        room,
        party_id
    )
    .fetch_optional(conn)
    .await?;
    found
        .map(|_| ())
        .ok_or_else(|| AppError::invalid("room_id", "not_found"))
}

/// 400 unless `blocker` is another open quest of the party that does not (indirectly) wait for
/// `quest_id`.
pub async fn check_blocker(
    conn: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
    blocker: Option<&str>,
) -> AppResult<()> {
    let Some(mut current) = blocker.map(str::to_owned) else {
        return Ok(());
    };
    let open = sqlx::query_scalar!(
        "SELECT id FROM quests WHERE id = ? AND party_id = ? AND status = 'open'",
        current,
        party_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if open.is_none() || current == quest_id {
        return Err(AppError::invalid("blocked_by", "invalid"));
    }
    // ponytail: walks the chain one query per link; chains stay short in a household.
    for _ in 0..50 {
        let next = sqlx::query_scalar!("SELECT blocked_by FROM quests WHERE id = ?", current)
            .fetch_optional(&mut *conn)
            .await?
            .flatten();
        match next {
            Some(n) if n == quest_id => return Err(AppError::invalid("blocked_by", "cycle")),
            Some(n) => current = n,
            None => return Ok(()),
        }
    }
    Err(AppError::invalid("blocked_by", "cycle"))
}

/// Replaces the steps of a quest; 409 `steps_started` once one is checked.
pub async fn set_steps(
    conn: &mut SqliteConnection,
    quest_id: &str,
    steps: &[String],
) -> AppResult<()> {
    let started = sqlx::query_scalar!(
        "SELECT id FROM quest_steps WHERE quest_id = ? AND done_at IS NOT NULL LIMIT 1",
        quest_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if started.is_some() {
        return Err(AppError::conflict("steps_started"));
    }
    sqlx::query!("DELETE FROM quest_steps WHERE quest_id = ?", quest_id)
        .execute(&mut *conn)
        .await?;
    for (position, title) in steps.iter().enumerate() {
        let (id, position) = (new_id(), position as i64);
        sqlx::query!(
            "INSERT INTO quest_steps (id, quest_id, position, title) VALUES (?, ?, ?, ?)",
            id,
            quest_id,
            position,
            title
        )
        .execute(&mut *conn)
        .await?;
    }
    Ok(())
}

/// Copies the steps of `from` to `to`, unchecked (the next occurrence of a series).
pub async fn copy_steps(conn: &mut SqliteConnection, from: &str, to: &str) -> AppResult<()> {
    let titles = sqlx::query_scalar!(
        "SELECT title FROM quest_steps WHERE quest_id = ? ORDER BY position",
        from
    )
    .fetch_all(&mut *conn)
    .await?;
    set_steps(conn, to, &titles).await
}

/// Who earns what for completing a quest: `(user, reason, xp)`. Steps share the XP by how many
/// each member checked; named helpers get the full XP; a proof photo adds 10 % for the completer.
pub async fn shares(
    conn: &mut SqliteConnection,
    quest_id: &str,
    completer: &str,
    helpers: &[String],
    base: i64,
) -> AppResult<Vec<(String, &'static str, i64)>> {
    let done = sqlx::query_scalar!(
        r#"SELECT done_by AS "done_by!" FROM quest_steps WHERE quest_id = ? AND done_by IS NOT NULL"#,
        quest_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let total = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM quest_steps WHERE quest_id = ?"#,
        quest_id
    )
    .fetch_one(&mut *conn)
    .await?;
    let share = |user: &str| {
        if total == 0 {
            return base;
        }
        let mine = done.iter().filter(|d| *d == user).count() as i64;
        (base * mine / total).max(1)
    };
    let mut completer_xp = share(completer);
    let photo = sqlx::query_scalar!(
        "SELECT quest_id FROM quest_photos WHERE quest_id = ?",
        quest_id
    )
    .fetch_optional(&mut *conn)
    .await?;
    if photo.is_some() {
        completer_xp += (completer_xp * game::PHOTO_BONUS_PCT / 100).max(1);
    }
    let mut out = vec![(completer.to_owned(), "completed", completer_xp)];
    let mut others: BTreeSet<String> = done.iter().cloned().collect();
    others.extend(helpers.iter().cloned());
    others.remove(completer);
    for other in others {
        // A named helper gets a share of the base, or their steps' share if that is more.
        let xp = match (helpers.contains(&other), total) {
            (true, 0) => game::helper_xp(base),
            (true, _) => game::helper_xp(base).max(share(&other)),
            (false, _) => share(&other),
        };
        out.push((other, "helped", xp));
    }
    Ok(out)
}

/// 409 if steps are open or the quest waits for another one.
pub async fn check_completable(conn: &mut SqliteConnection, quest_id: &str) -> AppResult<()> {
    let q = sqlx::query!(
        r#"SELECT (SELECT COUNT(*) FROM quest_steps WHERE quest_id = ?1 AND done_at IS NULL) AS "open!: i64",
                  (SELECT b.id FROM quests q JOIN quests b ON b.id = q.blocked_by
                   WHERE q.id = ?1 AND b.status = 'open') AS "blocker?: String""#,
        quest_id
    )
    .fetch_one(conn)
    .await?;
    if q.blocker.is_some() {
        return Err(AppError::conflict("quest_blocked"));
    }
    if q.open > 0 {
        return Err(AppError::conflict("steps_open"));
    }
    Ok(())
}

pub(super) async fn open_quest_tz(
    conn: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
) -> AppResult<String> {
    let q = sqlx::query!(
        "SELECT q.status, p.time_zone FROM quests q JOIN parties p ON p.id = q.party_id
         WHERE q.id = ? AND q.party_id = ?",
        quest_id,
        party_id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(AppError::not_found)?;
    if q.status != "open" {
        return Err(AppError::conflict("quest_already_completed"));
    }
    Ok(q.time_zone)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub(super) struct StepCheck {
    done: bool,
}

pub(super) async fn check_step(
    State(state): State<AppState>,
    user: AuthUser,
    Path((quest_id, step_id)): Path<(String, String)>,
    Json(req): Json<StepCheck>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_tz(&mut tx, party_id, &quest_id).await?;
    let step = sqlx::query!(
        "SELECT done_by FROM quest_steps WHERE id = ? AND quest_id = ?",
        step_id,
        quest_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if req.done {
        let now = time::now_str();
        sqlx::query!(
            "UPDATE quest_steps SET done_by = ?, done_at = ? WHERE id = ? AND done_at IS NULL",
            user.id,
            now,
            step_id
        )
        .execute(&mut *tx)
        .await?;
    } else if step.done_by.is_some() {
        if step.done_by.as_deref() != Some(user.id.as_str()) {
            return Err(AppError::forbidden());
        }
        sqlx::query!(
            "UPDATE quest_steps SET done_by = NULL, done_at = NULL WHERE id = ?",
            step_id
        )
        .execute(&mut *tx)
        .await?;
    }
    let quest = crate::quests::load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}
