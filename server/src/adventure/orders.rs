// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Weekly guild orders: a goal per week, gold for every member.

use jiff::{Timestamp, ToSpan, tz::TimeZone};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    activity,
    error::AppResult,
    game,
    play::{self},
    time,
};

use super::*;

/// The ISO week of `now` in the party's time zone and its UTC bounds.
fn week_bounds(tz: &TimeZone, now: Timestamp) -> (String, String, String) {
    let today = now.to_zoned_datetime(tz.clone()).date();
    let monday = today
        .checked_sub(i64::from(today.weekday().to_monday_one_offset() - 1).days())
        .expect("valid date");
    let next = monday.checked_add(7.days()).expect("valid date");
    (
        play::iso_week(today),
        time::day_start(monday, tz),
        time::day_start(next, tz),
    )
}

/// The three orders of a week, the same for a party all week.
/// Three orders for the week; the room order only while the party has rooms.
pub(super) fn pick_orders(party_id: &str, week: &str, rooms: bool) -> Vec<&'static str> {
    let mut keys = ORDER_KEYS.to_vec();
    keys.retain(|k| rooms || *k != "rooms");
    keys.sort_by_key(|k| hash(&format!("{party_id}{week}{k}")));
    keys.truncate(3);
    keys
}

fn order_target(key: &str, members: i64) -> i64 {
    match key {
        "quests" => 5 * members,
        "hard" => 2 * members,
        _ => 3,
    }
}

async fn ensure_orders(db: &mut SqliteConnection, party_id: &str, week: &str) -> AppResult<()> {
    let members = crate::party::member_count(db, party_id).await?.max(1);
    let rooms = crate::features::on(db, party_id, crate::features::Feature::Rooms).await?;
    for key in pick_orders(party_id, week, rooms) {
        let target = order_target(key, members);
        sqlx::query!(
            "INSERT OR IGNORE INTO guild_orders (party_id, week, key, target) VALUES (?, ?, ?, ?)",
            party_id,
            week,
            key,
            target
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

/// Progress of every order kind from the completions in `[from, to)`.
async fn order_progress(
    db: &mut SqliteConnection,
    party_id: &str,
    from: &str,
    to: &str,
) -> AppResult<Value> {
    let p = sqlx::query!(
        r#"SELECT COUNT(*) AS "quests!: i64",
                  COALESCE(SUM(q.difficulty IN ('hard', 'epic')), 0) AS "hard!: i64",
                  COALESCE(SUM(EXISTS (SELECT 1 FROM xp_awards h WHERE h.quest_id = q.id AND h.reason = 'helped')), 0)
                      AS "helped!: i64",
                  COUNT(DISTINCT q.room_id) AS "rooms!: i64",
                  COALESCE(SUM(q.category = 'kitchen'), 0) AS "kitchen!: i64",
                  COALESCE(SUM(q.category = 'cleaning'), 0) AS "cleaning!: i64",
                  COALESCE(SUM(q.category = 'laundry'), 0) AS "laundry!: i64",
                  COALESCE(SUM(q.category = 'garden'), 0) AS "garden!: i64"
           FROM quest_completions c JOIN quests q ON q.id = c.quest_id
           WHERE q.party_id = ? AND c.completed_at >= ? AND c.completed_at < ?"#,
        party_id,
        from,
        to
    )
    .fetch_one(db)
    .await?;
    Ok(json!({
        "quests": p.quests, "hard": p.hard, "helped": p.helped, "rooms": p.rooms,
        "kitchen": p.kitchen, "cleaning": p.cleaning, "laundry": p.laundry, "garden": p.garden,
    }))
}

pub(super) async fn orders_json(
    db: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<Vec<Value>> {
    let (week, from, to) = week_bounds(tz, now);
    ensure_orders(db, party_id, &week).await?;
    let progress = order_progress(db, party_id, &from, &to).await?;
    Ok(sqlx::query!(
        "SELECT key, target, done_at FROM guild_orders WHERE party_id = ? AND week = ? ORDER BY key",
        party_id,
        week
    )
    .fetch_all(db)
    .await?
    .into_iter()
    .map(|o| {
        let done = progress[&o.key].as_i64().unwrap_or(0).min(o.target);
        json!({ "key": o.key, "target": o.target, "progress": done, "reward": game::ORDER_REWARD, "done_at": o.done_at })
    })
    .collect())
}

pub(super) async fn check_orders(
    tx: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<()> {
    let (week, ..) = week_bounds(tz, now);
    let at = time::fmt(now);
    for order in orders_json(tx, party_id, tz, now).await? {
        if !order["done_at"].is_null() || order["progress"] != order["target"] {
            continue;
        }
        let key = order["key"].as_str().unwrap_or_default();
        sqlx::query!(
            "UPDATE guild_orders SET done_at = ? WHERE party_id = ? AND week = ? AND key = ?",
            at,
            party_id,
            week,
            key
        )
        .execute(&mut *tx)
        .await?;
        pay_all(tx, party_id, game::ORDER_REWARD).await?;
        let data = json!({ "key": key, "reward": game::ORDER_REWARD });
        activity::add(tx, party_id, None, "order_fulfilled", None, data).await?;
    }
    Ok(())
}
