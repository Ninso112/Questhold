// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Seasons: tiers by the XP of each meteorological season, gold for every member.

use jiff::{Timestamp, ToSpan, civil::Date, tz::TimeZone};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{activity, error::AppResult, game, time};

use super::*;

/// The meteorological season of a day: key, name, first and last day.
pub fn season(day: Date) -> (String, &'static str, Date, Date) {
    let (name, year, month) = match day.month() {
        3..=5 => ("spring", day.year(), 3),
        6..=8 => ("summer", day.year(), 6),
        9..=11 => ("autumn", day.year(), 9),
        12 => ("winter", day.year(), 12),
        _ => ("winter", day.year() - 1, 12),
    };
    let starts = Date::new(year, month, 1).expect("valid date");
    let ends = starts
        .checked_add(3.months())
        .and_then(|d| d.yesterday())
        .expect("valid date");
    (format!("{year}-{name}"), name, starts, ends)
}

pub(super) async fn season_json(
    db: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<Value> {
    let (key, name, starts, ends) = season(now.to_zoned_datetime(tz.clone()).date());
    let to = time::day_start(ends.tomorrow().expect("valid date"), tz);
    let xp = party_xp(db, party_id, &time::day_start(starts, tz), &to).await?;
    let members = crate::party::member_count(db, party_id).await?.max(1);
    let tiers: Vec<Value> = game::TIERS
        .iter()
        .map(|(tier, per, reward)| {
            json!({ "tier": tier, "xp": per * members, "reward": reward, "reached": xp >= per * members })
        })
        .collect();
    Ok(
        json!({ "key": key, "name": name, "starts": starts.to_string(), "ends": ends.to_string(), "xp": xp, "tiers": tiers }),
    )
}

pub(super) async fn check_season(
    tx: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<()> {
    let season = season_json(tx, party_id, tz, now).await?;
    let key = season["key"].as_str().unwrap_or_default().to_owned();
    let at = time::fmt(now);
    for (tier, _, reward) in game::TIERS {
        let reached = season["tiers"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|t| t["tier"] == tier && t["reached"] == true);
        if !reached {
            continue;
        }
        let new = sqlx::query!(
            "INSERT OR IGNORE INTO season_tiers (party_id, season, tier, reached_at) VALUES (?, ?, ?, ?)",
            party_id,
            key,
            tier,
            at
        )
        .execute(&mut *tx)
        .await?
        .rows_affected()
            == 1;
        if new {
            pay_all(tx, party_id, reward).await?;
            let data = json!({ "season": key, "tier": tier, "reward": reward });
            activity::add(tx, party_id, None, "season_tier", None, data).await?;
        }
    }
    Ok(())
}
