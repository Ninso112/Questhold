// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Hero profiles (ADR 0012, 0014): statistics, day streaks, badges, class, a member's deeds, the
//! party's load distribution and the AI description. Everything is derived from the XP awards of
//! the member's current party; nothing here is stored except the description.

use std::collections::{BTreeMap, BTreeSet};

use axum::{
    extract::{Path, State},
    response::IntoResponse,
};
use jiff::{civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    ai::Prompt,
    auth::AuthUser,
    error::{AppError, AppResult, Query},
    features::Feature,
    game, i18n, me,
    paging::{check_limit, page},
    story, time,
};

const PROMPT: &str = include_str!("../prompts/hero.v1.md");
/// One XP award of a member, oldest first.
pub struct Deed {
    pub at: String,
    pub reason: String,
    pub title: String,
    pub difficulty: String,
    pub category: String,
}

pub async fn deeds_of(
    db: &mut SqliteConnection,
    user_id: &str,
    party_id: &str,
) -> AppResult<Vec<Deed>> {
    Ok(sqlx::query_as!(
        Deed,
        r#"SELECT a.created_at AS at, a.reason, q.title, q.difficulty, q.category
           FROM xp_awards a JOIN quests q ON q.id = a.quest_id
           WHERE a.user_id = ? AND q.party_id = ? ORDER BY a.created_at, a.id"#,
        user_id,
        party_id
    )
    .fetch_all(db)
    .await?)
}

/// The member's deeds in the party since `since` (a stored instant), oldest first.
pub async fn deeds_since(
    db: &mut SqliteConnection,
    user_id: &str,
    party_id: &str,
    since: &str,
) -> AppResult<Vec<Deed>> {
    Ok(sqlx::query_as!(
        Deed,
        r#"SELECT a.created_at AS at, a.reason, q.title, q.difficulty, q.category
           FROM xp_awards a JOIN quests q ON q.id = a.quest_id
           WHERE a.user_id = ? AND q.party_id = ? AND a.created_at >= ? ORDER BY a.created_at, a.id"#,
        user_id,
        party_id,
        since
    )
    .fetch_all(db)
    .await?)
}

/// Days with a deed or a streak shield, in the party's time zone.
pub async fn streak_days(
    db: &mut SqliteConnection,
    user_id: &str,
    deeds: &[Deed],
    tz: &TimeZone,
) -> AppResult<BTreeSet<Date>> {
    let mut days: BTreeSet<Date> = deeds
        .iter()
        .filter_map(|d| time::local_day(&d.at, tz))
        .collect();
    let shields = sqlx::query_scalar!("SELECT day FROM shield_uses WHERE user_id = ?", user_id)
        .fetch_all(&mut *db)
        .await?;
    days.extend(shields.iter().filter_map(|d| d.parse::<Date>().ok()));
    // Rest days (ADR 0016) count like a shield; only those already begun.
    let today = crate::time::now().to_zoned_datetime(tz.clone()).date();
    days.extend(crate::household::rest_days(db, user_id, today).await?);
    Ok(days)
}

/// (current, best) streak of consecutive days. The current one still counts if today has no
/// deed yet but yesterday had.
pub fn streaks(days: &BTreeSet<Date>, today: Date) -> (i64, i64) {
    let mut best = 0;
    let mut run = 0;
    let mut previous: Option<Date> = None;
    for day in days {
        run = match previous {
            Some(p) if p.tomorrow().ok() == Some(*day) => run + 1,
            _ => 1,
        };
        best = best.max(run);
        previous = Some(*day);
    }
    let yesterday = today.yesterday().unwrap_or(today);
    let mut current = 0;
    let mut day = if days.contains(&today) {
        today
    } else {
        yesterday
    };
    while days.contains(&day) {
        current += 1;
        match day.yesterday() {
            Ok(d) => day = d,
            Err(_) => break,
        }
    }
    (current, best)
}

/// Badges with the time they were earned, oldest first.
pub fn badges(
    deeds: &[Deed],
    days: &BTreeSet<Date>,
    tz: &TimeZone,
    boss_wins: &[String],
    items: &[String],
) -> Vec<Value> {
    let mut earned: Vec<(&str, String)> = vec![];
    let mut nth = |key: &'static str, n: usize, times: &[&String]| {
        if let Some(at) = times.get(n - 1) {
            earned.push((key, (*at).clone()));
        }
    };
    let completed: Vec<&String> = deeds
        .iter()
        .filter(|d| d.reason == "completed")
        .map(|d| &d.at)
        .collect();
    let helped: Vec<&String> = deeds
        .iter()
        .filter(|d| d.reason == "helped")
        .map(|d| &d.at)
        .collect();
    let epic: Vec<&String> = deeds
        .iter()
        .filter(|d| d.reason == "completed" && d.difficulty == "epic")
        .map(|d| &d.at)
        .collect();
    for (key, n) in [
        ("first_quest", 1),
        ("quests_10", 10),
        ("quests_50", 50),
        ("quests_100", 100),
        ("quests_500", 500),
    ] {
        nth(key, n, &completed);
    }
    nth("helper_10", 10, &helped);
    nth("epic_1", 1, &epic);
    nth("epic_10", 10, &epic);
    let items: Vec<&String> = items.iter().collect();
    nth("collector_10", 10, &items);
    if let Some(at) = boss_wins.first() {
        earned.push(("boss_slayer", at.clone()));
    }
    // Day streaks: the first deed of the day the run reached its length.
    let first_of_day = |day: Date| {
        deeds
            .iter()
            .find(|d| time::local_day(&d.at, tz) == Some(day))
            .map_or_else(|| format!("{day}T00:00:00Z"), |d| d.at.clone())
    };
    let mut run = 0;
    let mut previous: Option<Date> = None;
    for day in days {
        run = match previous {
            Some(p) if p.tomorrow().ok() == Some(*day) => run + 1,
            _ => 1,
        };
        previous = Some(*day);
        for (key, n) in [("days_7", 7), ("days_30", 30)] {
            if run == n && !earned.iter().any(|(k, _)| *k == key) {
                earned.push((key, first_of_day(*day)));
            }
        }
    }
    earned.sort_by(|a, b| a.1.cmp(&b.1));
    earned
        .into_iter()
        .map(|(key, at)| json!({ "key": key, "earned_at": at }))
        .collect()
}

/// Days since anyone in the party last completed a quest (0 without any yet).
pub async fn party_idle_days(
    db: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    today: Date,
) -> AppResult<i64> {
    let last = sqlx::query_scalar!(
        r#"SELECT MAX(c.completed_at) AS "at?: String" FROM quest_completions c JOIN quests q ON q.id = c.quest_id
           WHERE q.party_id = ?"#,
        party_id
    )
    .fetch_one(db)
    .await?;
    Ok(last
        .and_then(|at| time::local_day(&at, tz))
        .map(|day| i64::from((today - day).get_days()))
        .unwrap_or(0))
}

/// `GET /party/members/{id}/profile`
pub async fn profile(
    State(state): State<AppState>,
    user: AuthUser,
    Path(member_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    let m = sqlx::query!(
        r#"SELECT username, party_role AS "party_role!", joined_at AS "joined_at!" FROM users
           WHERE id = ? AND party_id = ?"#,
        member_id,
        party_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(AppError::not_found)?;
    let character = me::load_character(&mut *conn, &member_id)
        .await?
        .ok_or_else(AppError::not_found)?;
    let tz = crate::party::time_zone(&mut conn, party_id).await?;
    let today = time::now().to_zoned_datetime(tz.clone()).date();
    let deeds = deeds_of(&mut conn, &member_id, party_id).await?;
    let days = streak_days(&mut conn, &member_id, &deeds, &tz).await?;
    let (current_streak, best_streak) = streaks(&days, today);

    let since = time::fmt(time::now() - jiff::SignedDuration::from_hours(24 * game::CLASS_DAYS));
    let class = game::class_of(
        deeds
            .iter()
            .filter(|d| d.at >= since)
            .map(|d| d.category.as_str()),
    );
    let mut counts: BTreeMap<&str, i64> = BTreeMap::new();
    for d in &deeds {
        *counts.entry(&d.title).or_default() += 1;
    }
    let mut favorites: Vec<(&str, i64)> = counts.into_iter().collect();
    favorites.sort_by(|a, b| b.1.cmp(&a.1).then(a.0.cmp(b.0)));
    favorites.truncate(3);
    let completed = deeds.iter().filter(|d| d.reason == "completed").count();
    let helped = deeds.len() - completed;

    let boss_wins = sqlx::query_scalar!(
        r#"SELECT b.defeated_at AS "at!" FROM bosses b WHERE b.party_id = ? AND b.defeated_at IS NOT NULL
           ORDER BY b.defeated_at"#,
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    // A defeated boss counts for members who dealt damage in its week.
    let deed_weeks: BTreeSet<String> = deeds
        .iter()
        .filter_map(|d| time::local_day(&d.at, &tz))
        .map(crate::play::iso_week)
        .collect();
    let boss_wins: Vec<String> = boss_wins
        .into_iter()
        .filter(|at| {
            time::local_day(at, &tz).is_some_and(|d| deed_weeks.contains(&crate::play::iso_week(d)))
        })
        .collect();
    let inventory = sqlx::query!(
        "SELECT item_key, displayed, obtained_at FROM inventory WHERE user_id = ? ORDER BY obtained_at, item_key",
        member_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let obtained: Vec<String> = inventory.iter().map(|i| i.obtained_at.clone()).collect();
    let badges = if user.features.on(Feature::Achievements) {
        badges(&deeds, &days, &tz, &boss_wins, &obtained)
    } else {
        vec![]
    };

    let mut member = me::character_json(&character);
    let obj = member.as_object_mut().expect("object");
    obj.insert("username".into(), json!(m.username));
    obj.insert("party_role".into(), json!(m.party_role));
    obj.insert("joined_at".into(), json!(m.joined_at));
    if let Some(pet) = obj.get_mut("pet").filter(|p| p.is_object()) {
        let fed_until =
            sqlx::query_scalar!("SELECT fed_until FROM pets WHERE user_id = ?", member_id)
                .fetch_one(&mut *conn)
                .await?;
        let fed = fed_until.is_some_and(|f| !time::is_past(&f));
        let idle = party_idle_days(&mut conn, party_id, &tz, today).await?;
        pet["mood"] = json!(game::pet_mood(idle, fed));
        pet["fed"] = json!(fed);
    }

    let stats = json!({
        "quests_completed": completed,
        "quests_helped": helped,
        "current_day_streak": current_streak,
        "best_day_streak": best_streak,
        "favorite_chores": favorites.iter().map(|(t, n)| json!({ "title": t, "count": n })).collect::<Vec<_>>(),
    });
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *conn)
        .await?;
    let recent: Vec<&str> = deeds
        .iter()
        .rev()
        .take(10)
        .map(|d| d.title.as_str())
        .collect();
    let data = json!({
        "name": character.display_name,
        "epithet": character.epithet,
        "title": game::title_key(game::level_for_xp(character.xp)),
        "level": game::level_for_xp(character.xp),
        "class": class,
        "stats": stats,
        "recent_deeds": recent,
        "badges": badges.iter().map(|b| b["key"].clone()).collect::<Vec<_>>(),
        "pet": if user.features.on(Feature::Pets) { obj_pet(&member) } else { Value::Null },
    });
    let fallback = match favorites.first() {
        Some((favorite, _)) => i18n::message_with(
            &locale,
            "hero-fallback",
            &[
                ("name", character.display_name.clone().into()),
                ("completed", (completed as i64).into()),
                ("helped", (helped as i64).into()),
                ("favorite", (*favorite).to_owned().into()),
            ],
        ),
        None => i18n::message_with(
            &locale,
            "hero-fallback-new",
            &[("name", character.display_name.clone().into())],
        ),
    };
    let (description, pending) = description(
        &state,
        &mut conn,
        party_id,
        &member_id,
        &locale,
        &today.to_string(),
        data,
        fallback,
    )
    .await?;
    let items: Vec<Value> = inventory
        .into_iter()
        .map(|i| json!({ "key": i.item_key, "displayed": i.displayed != 0, "obtained_at": i.obtained_at }))
        .collect();
    Ok(axum::Json(json!({
        "member": member,
        "class": class,
        "stats": stats,
        "badges": badges,
        "items": items,
        "description": description,
        "description_pending": pending,
    })))
}

fn obj_pet(member: &Value) -> Value {
    member["pet"].clone()
}

/// Today's description, or the previous one (or a template) while a new one is written.
#[allow(clippy::too_many_arguments)]
async fn description(
    state: &AppState,
    db: &mut SqliteConnection,
    party_id: &str,
    member_id: &str,
    locale: &str,
    today: &str,
    data: Value,
    fallback: String,
) -> AppResult<(String, bool)> {
    let stored = sqlx::query!(
        "SELECT day, text FROM hero_descriptions WHERE user_id = ? AND locale = ?",
        member_id,
        locale
    )
    .fetch_optional(db)
    .await?;
    if let Some(row) = &stored
        && row.day == today
    {
        return Ok((row.text.clone(), false));
    }
    if !state.ai.enabled() {
        return Ok((fallback, false));
    }
    let key = format!("hero:{member_id}:{locale}");
    if state.start(&key) {
        let state = state.clone();
        let (party_id, member_id, locale, today) = (
            party_id.to_owned(),
            member_id.to_owned(),
            locale.to_owned(),
            today.to_owned(),
        );
        let fallback = fallback.clone();
        tokio::spawn(async move {
            if let Err(e) = write_description(
                &state, &party_id, &member_id, &locale, &today, &data, fallback,
            )
            .await
            {
                tracing::error!(member_id, error = ?e, "storing a hero description failed");
            }
            state.done(&key);
        });
    }
    Ok((stored.map_or(fallback, |row| row.text), true))
}

async fn write_description(
    state: &AppState,
    party_id: &str,
    member_id: &str,
    locale: &str,
    today: &str,
    data: &Value,
    fallback: String,
) -> AppResult<()> {
    let text = if story::reserve(state, party_id).await? {
        let style = crate::style::party_style(state, party_id).await?.style;
        let prompt = Prompt {
            system: PROMPT
                .replace("{language}", locale)
                .replace("{style}", &state.styles.instructions(&style)),
            user: format!(
                "Describe this hero.\n\n<hero_data>\n{}\n</hero_data>",
                story::as_data(data)
            ),
            schema: json!({
                "type": "object",
                "properties": { "text": { "type": "string" } },
                "required": ["text"],
                "additionalProperties": false,
            }),
        };
        match state.ai.generate(&prompt, validate).await {
            Ok(text) => text,
            Err(e) => {
                tracing::warn!(error = %e, "hero description failed; using a template");
                fallback
            }
        }
    } else {
        fallback
    };
    sqlx::query!(
        "INSERT INTO hero_descriptions (user_id, locale, day, text) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id, locale) DO UPDATE SET day = ?3, text = ?4",
        member_id,
        locale,
        today,
        text
    )
    .execute(&state.db)
    .await?;
    Ok(())
}

fn validate(v: &Value) -> Result<String, String> {
    let text = v["text"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("`text` must be a non-empty string")?;
    if text.chars().count() > 450 {
        return Err("`text` is longer than 450 characters".into());
    }
    Ok(text.to_owned())
}

#[derive(Deserialize)]
pub struct PageQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

/// `GET /party/members/{id}/deeds`: quests the member completed or helped with, newest first.
pub async fn deeds(
    State(state): State<AppState>,
    user: AuthUser,
    Path(member_id): Path<String>,
    Query(q): Query<PageQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let limit = check_limit(q.limit)?;
    let mut conn = state.db.acquire().await?;
    sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = ? AND party_id = ?",
        member_id,
        party_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .ok_or_else(AppError::not_found)?;
    let before = q.cursor.unwrap_or_else(|| "~".into());
    let fetch = limit + 1;
    let rows = sqlx::query!(
        "SELECT a.id, a.quest_id, a.reason, a.amount, a.created_at, q.title, q.story_title, q.difficulty, q.category
         FROM xp_awards a JOIN quests q ON q.id = a.quest_id
         WHERE a.user_id = ? AND q.party_id = ? AND a.id < ? ORDER BY a.id DESC LIMIT ?",
        member_id,
        party_id,
        before,
        fetch
    )
    .fetch_all(&mut *conn)
    .await?;
    let (rows, next) = page(rows, limit, |r| r.id.clone());
    let items: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "quest_id": r.quest_id, "title": r.title, "story_title": r.story_title,
                "difficulty": r.difficulty, "category": r.category, "xp": r.amount,
                "reason": r.reason, "completed_at": r.created_at,
            })
        })
        .collect();
    Ok(axum::Json(json!({ "items": items, "next_cursor": next })))
}

#[derive(Deserialize)]
pub struct StatsQuery {
    days: Option<i64>,
}

/// `GET /party/stats?days=7`: what each member did recently.
pub async fn stats(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<StatsQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let days = q.days.unwrap_or(7);
    if !(1..=90).contains(&days) {
        return Err(AppError::invalid("days", "out_of_range"));
    }
    let since = time::fmt(time::now() - jiff::SignedDuration::from_hours(24 * days));
    let members: Vec<Value> = sqlx::query!(
        r#"SELECT u.id AS "user_id!",
                  COALESCE(SUM(a.amount), 0) AS "xp!: i64",
                  COALESCE(SUM(a.reason = 'completed'), 0) AS "completed!: i64",
                  COALESCE(SUM(a.reason = 'helped'), 0) AS "helped!: i64"
           FROM users u
           LEFT JOIN (SELECT a.* FROM xp_awards a JOIN quests q ON q.id = a.quest_id
                      WHERE q.party_id = ?1 AND a.created_at >= ?2) a ON a.user_id = u.id
           WHERE u.party_id = ?1 GROUP BY u.id ORDER BY u.joined_at, u.id"#,
        party_id,
        since
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|r| {
        json!({ "user_id": r.user_id, "xp": r.xp, "quests_completed": r.completed, "quests_helped": r.helped })
    })
    .collect();
    Ok(axum::Json(json!({ "days": days, "members": members })))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn d(s: &str) -> Date {
        s.parse().unwrap()
    }

    #[test]
    fn streaks_count_consecutive_days() {
        let days: BTreeSet<Date> = [
            "2026-12-01",
            "2026-12-02",
            "2026-12-03",
            "2026-12-07",
            "2026-12-08",
        ]
        .into_iter()
        .map(d)
        .collect();
        assert_eq!(streaks(&days, d("2026-12-08")), (2, 3));
        assert_eq!(streaks(&days, d("2026-12-09")), (2, 3));
        assert_eq!(streaks(&days, d("2026-12-10")), (0, 3));
        assert_eq!(streaks(&BTreeSet::new(), d("2026-12-10")), (0, 0));
    }

    #[test]
    fn badges_follow_milestones() {
        let deed = |at: &str, reason: &str, difficulty: &str| Deed {
            at: at.into(),
            reason: reason.into(),
            title: "t".into(),
            difficulty: difficulty.into(),
            category: "other".into(),
        };
        let mut deeds = vec![deed("2026-12-01T10:00:00Z", "completed", "epic")];
        for i in 2..=8 {
            deeds.push(deed(
                &format!("2026-12-0{i}T10:00:00Z"),
                "completed",
                "easy",
            ));
        }
        let tz = TimeZone::UTC;
        let days: BTreeSet<Date> = deeds
            .iter()
            .filter_map(|x| time::local_day(&x.at, &tz))
            .collect();
        let keys: Vec<String> = badges(&deeds, &days, &tz, &[], &[])
            .iter()
            .map(|b| b["key"].as_str().unwrap().to_owned())
            .collect();
        assert_eq!(keys, ["first_quest", "epic_1", "days_7"]);
    }
}
