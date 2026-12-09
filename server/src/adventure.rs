// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Party goals (ADR 0017): seasons, the campaign, weekly guild orders, buildings, rare events and
//! duels, and `GET /party/adventure` that shows them together.

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
    routing::{delete, get, post},
};
use jiff::{SignedDuration, Timestamp, ToSpan, civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    ai::Prompt,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json},
    i18n, new_id,
    play::{self, party_locales, party_tz, texts_for},
    push,
    rewards::{earn, spend},
    story, time,
};

const PROMPT: &str = include_str!("../prompts/campaign.v1.md");
const TEMPLATE_CHAPTERS: i64 = 5;
const CHAPTER_XP_PER_MEMBER: i64 = 400;
const CHAPTER_REWARD: i64 = 100;
const ORDER_REWARD: i64 = 60;
/// Season tiers: name, XP per member, gold for every member.
pub const TIERS: [(&str, i64, i64); 3] = [
    ("bronze", 300, 50),
    ("silver", 1000, 150),
    ("gold", 2500, 400),
];
const ORDER_KEYS: [&str; 8] = [
    "quests", "hard", "helped", "rooms", "kitchen", "cleaning", "laundry", "garden",
];
/// Buildings and their highest level.
pub const BUILDINGS: [(&str, i64); 3] = [("library", 5), ("tavern", 5), ("watchtower", 2)];
const BUILDING_COST: i64 = 500;
/// Rare events and how long they last, in minutes.
pub const EVENTS: [(&str, i64); 4] = [
    ("blessing", 120),
    ("golden_hour", 60),
    ("meteor_shower", 1440),
    ("wandering_merchant", 1440),
];
/// One chance in this many per party and scheduler minute: about every two days.
const EVENT_ODDS: u32 = 2880;
const MAX_STAKE: i64 = 500;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/adventure", get(adventure))
        .route("/buildings/{key}/donate", post(donate))
        .route("/duels", post(challenge))
        .route("/duels/{id}", delete(withdraw))
        .route("/duels/{id}/accept", post(accept))
        .route("/duels/{id}/decline", post(decline))
}

// ---------- shared helpers ----------

/// The UTC instant a local day starts, as stored.
pub fn day_start(day: Date, tz: &TimeZone) -> String {
    time::fmt(
        day.to_zoned_datetime(tz.clone())
            .map_or(Timestamp::UNIX_EPOCH, |z| z.timestamp()),
    )
}

async fn members(db: &mut SqliteConnection, party_id: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM users WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(db)
    .await?)
}

async fn pay_all(db: &mut SqliteConnection, party_id: &str, amount: i64) -> AppResult<()> {
    sqlx::query!(
        "UPDATE users SET gold = gold + ? WHERE party_id = ?",
        amount,
        party_id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// A feed entry nobody in particular caused.
async fn party_activity(
    db: &mut SqliteConnection,
    party_id: &str,
    kind: &str,
    data: Value,
) -> AppResult<String> {
    let (id, data, now) = (new_id(), data.to_string(), time::now_str());
    sqlx::query!(
        "INSERT INTO activities (id, party_id, actor_id, type, quest_id, data, created_at)
         VALUES (?, ?, NULL, ?, NULL, ?, ?)",
        id,
        party_id,
        kind,
        data,
        now
    )
    .execute(db)
    .await?;
    Ok(id)
}

fn hash(seed: &str) -> u64 {
    seed.bytes().fold(0xcbf2_9ce4_8422_2325, |h, b| {
        (h ^ u64::from(b)).wrapping_mul(0x100_0000_01b3)
    })
}

/// Party quest XP awarded in `[from, to)`.
async fn party_xp(
    db: &mut SqliteConnection,
    party_id: &str,
    from: &str,
    to: &str,
) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(a.amount), 0) AS "xp!: i64" FROM xp_awards a JOIN quests q ON q.id = a.quest_id
           WHERE q.party_id = ? AND a.created_at >= ? AND a.created_at < ?"#,
        party_id,
        from,
        to
    )
    .fetch_one(db)
    .await?)
}

/// After the awards of a completion: campaign, season tiers and guild orders. Returns the chapters
/// whose texts the AI should write once the transaction is committed.
pub async fn after_completion(
    tx: &mut SqliteConnection,
    party_id: &str,
    xp: i64,
    ai: bool,
) -> AppResult<Vec<i64>> {
    let tz = party_tz(tx, party_id).await?;
    let now = time::now();
    check_season(tx, party_id, &tz, now).await?;
    check_orders(tx, party_id, &tz, now).await?;
    advance_campaign(tx, party_id, xp, ai).await
}

// ---------- seasons ----------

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

async fn season_json(
    db: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<Value> {
    let (key, name, starts, ends) = season(now.to_zoned_datetime(tz.clone()).date());
    let to = day_start(ends.tomorrow().expect("valid date"), tz);
    let xp = party_xp(db, party_id, &day_start(starts, tz), &to).await?;
    let members = members(db, party_id).await?.max(1);
    let tiers: Vec<Value> = TIERS
        .iter()
        .map(|(tier, per, reward)| {
            json!({ "tier": tier, "xp": per * members, "reward": reward, "reached": xp >= per * members })
        })
        .collect();
    Ok(
        json!({ "key": key, "name": name, "starts": starts.to_string(), "ends": ends.to_string(), "xp": xp, "tiers": tiers }),
    )
}

async fn check_season(
    tx: &mut SqliteConnection,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<()> {
    let season = season_json(tx, party_id, tz, now).await?;
    let key = season["key"].as_str().unwrap_or_default().to_owned();
    let at = time::fmt(now);
    for (tier, _, reward) in TIERS {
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
            party_activity(tx, party_id, "season_tier", data).await?;
        }
    }
    Ok(())
}

// ---------- campaign ----------

fn template_chapter(locales: &[String], chapter: i64) -> Value {
    let n = (chapter - 1) % TEMPLATE_CHAPTERS + 1;
    let texts: serde_json::Map<String, Value> = locales
        .iter()
        .map(|locale| {
            let title = i18n::message(locale, &format!("chapter-{n}-title"));
            let text = i18n::message(locale, &format!("chapter-{n}-text"));
            (locale.clone(), json!({ "title": title, "text": text }))
        })
        .collect();
    Value::Object(texts)
}

/// The unfinished chapter, created when there is none: (chapter, goal, progress).
async fn current_chapter(
    db: &mut SqliteConnection,
    party_id: &str,
    ai: bool,
) -> AppResult<(i64, i64, i64)> {
    if let Some(c) = sqlx::query!(
        "SELECT chapter, goal, progress FROM campaign_chapters
         WHERE party_id = ? AND completed_at IS NULL ORDER BY chapter DESC LIMIT 1",
        party_id
    )
    .fetch_optional(&mut *db)
    .await?
    {
        return Ok((c.chapter, c.goal, c.progress));
    }
    let chapter = sqlx::query_scalar!(
        r#"SELECT COALESCE(MAX(chapter), 0) + 1 AS "n!: i64" FROM campaign_chapters WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *db)
    .await?;
    let goal = CHAPTER_XP_PER_MEMBER * members(db, party_id).await?.max(1);
    let texts = template_chapter(&party_locales(db, party_id).await?, chapter).to_string();
    let status = if ai { "pending" } else { "ready" };
    sqlx::query!(
        "INSERT INTO campaign_chapters (party_id, chapter, goal, texts, status) VALUES (?, ?, ?, ?, ?)",
        party_id,
        chapter,
        goal,
        texts,
        status
    )
    .execute(&mut *db)
    .await?;
    Ok((chapter, goal, 0))
}

async fn advance_campaign(
    tx: &mut SqliteConnection,
    party_id: &str,
    mut xp: i64,
    ai: bool,
) -> AppResult<Vec<i64>> {
    let mut written = vec![];
    loop {
        let (chapter, goal, progress) = current_chapter(tx, party_id, ai).await?;
        if progress + xp < goal {
            let progress = progress + xp;
            sqlx::query!(
                "UPDATE campaign_chapters SET progress = ? WHERE party_id = ? AND chapter = ?",
                progress,
                party_id,
                chapter
            )
            .execute(&mut *tx)
            .await?;
            return Ok(written);
        }
        xp -= goal - progress;
        let now = time::now_str();
        sqlx::query!(
            "UPDATE campaign_chapters SET progress = goal, completed_at = ? WHERE party_id = ? AND chapter = ?",
            now,
            party_id,
            chapter
        )
        .execute(&mut *tx)
        .await?;
        pay_all(tx, party_id, CHAPTER_REWARD).await?;
        let data = json!({ "chapter": chapter, "reward": CHAPTER_REWARD });
        party_activity(tx, party_id, "chapter_completed", data).await?;
        if ai {
            written.push(chapter + 1);
        }
    }
}

/// Writes a chapter's texts with the AI in the background (once per chapter at a time).
pub fn spawn_chapter(state: &AppState, party_id: &str, chapter: i64) {
    let key = format!("chapter:{party_id}:{chapter}");
    if !state.start(&key) {
        return;
    }
    let (state, party_id) = (state.clone(), party_id.to_owned());
    tokio::spawn(async move {
        if let Err(e) = write_chapter(&state, &party_id, chapter).await {
            tracing::error!(party_id, error = ?e, "writing the chapter failed");
        }
        state.done(&key);
    });
}

async fn write_chapter(state: &AppState, party_id: &str, chapter: i64) -> AppResult<()> {
    let mut conn = state.db.acquire().await?;
    let earlier = sqlx::query!(
        "SELECT texts FROM campaign_chapters WHERE party_id = ? AND chapter < ? ORDER BY chapter",
        party_id,
        chapter
    )
    .fetch_all(&mut *conn)
    .await?;
    let heroes = sqlx::query_scalar!(
        "SELECT display_name FROM users WHERE party_id = ?",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let chores = sqlx::query_scalar!(
        "SELECT q.title FROM quest_completions c JOIN quests q ON q.id = c.quest_id
         WHERE q.party_id = ? ORDER BY c.completed_at DESC LIMIT 8",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let stored = sqlx::query_scalar!(
        "SELECT texts FROM campaign_chapters WHERE party_id = ? AND chapter = ?",
        party_id,
        chapter
    )
    .fetch_one(&mut *conn)
    .await?;
    let mut texts: Value = serde_json::from_str(&stored).unwrap_or_default();
    let style = crate::style::party_style(state, party_id).await?.style;
    for locale in party_locales(&mut conn, party_id).await? {
        if !story::reserve(state, party_id).await? {
            break;
        }
        let earlier: Vec<Value> = earlier
            .iter()
            .map(|e| texts_for(&serde_json::from_str(&e.texts).unwrap_or_default(), &locale))
            .collect();
        let data = json!({
            "chapter": chapter,
            "earlier_titles": earlier.iter().map(|e| e["title"].clone()).collect::<Vec<_>>(),
            "last_chapter": earlier.last().map(|e| e["text"].clone()),
            "heroes": heroes,
            "recent_chores": chores,
        });
        let prompt = Prompt {
            system: PROMPT
                .replace("{language}", &locale)
                .replace("{style}", &state.styles.instructions(&style)),
            user: format!(
                "Write chapter {chapter}.\n\n<campaign_data>\n{}\n</campaign_data>",
                story::as_data(&data)
            ),
            schema: json!({
                "type": "object",
                "properties": { "title": { "type": "string" }, "text": { "type": "string" } },
                "required": ["title", "text"],
                "additionalProperties": false,
            }),
        };
        match state.ai.generate(&prompt, validate_chapter).await {
            Ok(t) => texts[locale] = t,
            Err(e) => tracing::warn!(error = %e, "chapter generation failed; keeping the template"),
        }
    }
    let texts = texts.to_string();
    sqlx::query!(
        "UPDATE campaign_chapters SET texts = ?, status = 'ready' WHERE party_id = ? AND chapter = ?",
        texts,
        party_id,
        chapter
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn validate_chapter(v: &Value) -> Result<Value, String> {
    let field = |key: &str, max: usize| -> Result<String, String> {
        let text = v[key]
            .as_str()
            .map(str::trim)
            .filter(|s| !s.is_empty())
            .ok_or_else(|| format!("`{key}` must be a non-empty string"))?;
        if text.chars().count() > max {
            return Err(format!("`{key}` is longer than {max} characters"));
        }
        Ok(text.to_owned())
    };
    let title = field("title", 80)?;
    if title.contains('\n') {
        return Err("`title` must be a single line".into());
    }
    Ok(json!({ "title": title, "text": field("text", 900)? }))
}

// ---------- guild orders ----------

/// The ISO week of `now` in the party's time zone and its UTC bounds.
fn week_bounds(tz: &TimeZone, now: Timestamp) -> (String, String, String) {
    let today = now.to_zoned_datetime(tz.clone()).date();
    let monday = today
        .checked_sub(i64::from(today.weekday().to_monday_one_offset() - 1).days())
        .expect("valid date");
    let next = monday.checked_add(7.days()).expect("valid date");
    (
        play::iso_week(today),
        day_start(monday, tz),
        day_start(next, tz),
    )
}

/// The three orders of a week, the same for a party all week.
fn pick_orders(party_id: &str, week: &str) -> Vec<&'static str> {
    let mut keys = ORDER_KEYS.to_vec();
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
    let members = members(db, party_id).await?.max(1);
    for key in pick_orders(party_id, week) {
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

async fn orders_json(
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
        json!({ "key": o.key, "target": o.target, "progress": done, "reward": ORDER_REWARD, "done_at": o.done_at })
    })
    .collect())
}

async fn check_orders(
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
        pay_all(tx, party_id, ORDER_REWARD).await?;
        let data = json!({ "key": key, "reward": ORDER_REWARD });
        party_activity(tx, party_id, "order_fulfilled", data).await?;
    }
    Ok(())
}

// ---------- buildings ----------

pub async fn building_level(
    db: &mut SqliteConnection,
    party_id: &str,
    key: &str,
) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        "SELECT level FROM buildings WHERE party_id = ? AND key = ?",
        party_id,
        key
    )
    .fetch_optional(db)
    .await?
    .unwrap_or(0))
}

async fn buildings_json(db: &mut SqliteConnection, party_id: &str) -> AppResult<Vec<Value>> {
    let mut out = vec![];
    for (key, max) in BUILDINGS {
        let (level, funds) = sqlx::query!(
            "SELECT level, funds FROM buildings WHERE party_id = ? AND key = ?",
            party_id,
            key
        )
        .fetch_optional(&mut *db)
        .await?
        .map_or((0, 0), |b| (b.level, b.funds));
        let next_cost = (level < max).then_some(BUILDING_COST * (level + 1));
        out.push(json!({ "key": key, "level": level, "max_level": max, "funds": funds, "next_cost": next_cost }));
    }
    Ok(out)
}

#[derive(Deserialize)]
struct Donation {
    amount: i64,
}

/// `POST /party/buildings/{key}/donate`: only as much gold as the top level still needs is taken.
async fn donate(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(req): Json<Donation>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let max = BUILDINGS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, m)| *m)
        .ok_or_else(AppError::not_found)?;
    if !(1..=10_000).contains(&req.amount) {
        return Err(AppError::invalid("amount", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (mut level, mut funds) = sqlx::query!(
        "SELECT level, funds FROM buildings WHERE party_id = ? AND key = ?",
        party_id,
        key
    )
    .fetch_optional(&mut *tx)
    .await?
    .map_or((0, 0), |b| (b.level, b.funds));
    let needed: i64 = (level + 1..=max).map(|l| BUILDING_COST * l).sum::<i64>() - funds;
    if needed <= 0 {
        return Err(AppError::conflict("building_maxed"));
    }
    let amount = req.amount.min(needed);
    spend(&mut tx, &user.id, amount).await?;
    funds += amount;
    while level < max && funds >= BUILDING_COST * (level + 1) {
        level += 1;
        funds -= BUILDING_COST * level;
        let data = json!({ "key": key, "level": level });
        auth::add_activity(&mut tx, party_id, &user.id, "building_raised", None, data).await?;
    }
    sqlx::query!(
        "INSERT INTO buildings (party_id, key, level, funds) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (party_id, key) DO UPDATE SET level = ?3, funds = ?4",
        party_id,
        key,
        level,
        funds
    )
    .execute(&mut *tx)
    .await?;
    let body = adventure_json(&state, &mut tx, &user).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

// ---------- rare events ----------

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
    let minutes = EVENTS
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
    party_activity(
        db,
        party_id,
        "event_started",
        json!({ "kind": kind, "ends_at": ends }),
    )
    .await
}

/// Scheduler: now and then a party without an event gets one.
pub async fn run_events(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let at = time::fmt(now);
    let parties = sqlx::query_scalar!(
        "SELECT id FROM parties p WHERE NOT EXISTS
           (SELECT 1 FROM events e WHERE e.party_id = p.id AND e.ends_at > ?)",
        at
    )
    .fetch_all(&state.db)
    .await?;
    let mut started = 0;
    for party_id in parties {
        if rand::random_range(0..EVENT_ODDS) != 0 {
            continue;
        }
        let kind = EVENTS[rand::random_range(0..EVENTS.len())].0;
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

// ---------- duels ----------

/// A member's quest XP in `[from, to)`.
async fn duel_xp(db: &mut SqliteConnection, user_id: &str, from: &str, to: &str) -> AppResult<i64> {
    Ok(sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount), 0) AS "xp!: i64" FROM xp_awards
           WHERE user_id = ? AND quest_id IS NOT NULL AND created_at >= ? AND created_at < ?"#,
        user_id,
        from,
        to
    )
    .fetch_one(db)
    .await?)
}

async fn duel_json(db: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    let d = sqlx::query!(
        "SELECT id, challenger_id, opponent_id, stake, days, status, starts_at, ends_at, winner_id
         FROM duels WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(&mut *db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let (mut a, mut b) = (0, 0);
    if let (Some(from), Some(to)) = (&d.starts_at, &d.ends_at) {
        let to = to.clone().min(time::now_str());
        a = duel_xp(db, &d.challenger_id, from, &to).await?;
        b = duel_xp(db, &d.opponent_id, from, &to).await?;
    }
    Ok(json!({
        "id": d.id, "challenger_id": d.challenger_id, "opponent_id": d.opponent_id, "stake": d.stake,
        "days": d.days, "status": d.status, "starts_at": d.starts_at, "ends_at": d.ends_at,
        "challenger_xp": a, "opponent_xp": b, "winner_id": d.winner_id,
    }))
}

#[derive(Deserialize)]
struct Challenge {
    opponent_id: String,
    stake: i64,
    days: i64,
}

/// `POST /party/duels`
async fn challenge(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<Challenge>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    if !(0..=MAX_STAKE).contains(&req.stake) {
        return Err(AppError::invalid("stake", "out_of_range"));
    }
    if !(1..=7).contains(&req.days) {
        return Err(AppError::invalid("days", "out_of_range"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let opponent = sqlx::query_scalar!(
        "SELECT id FROM users WHERE id = ? AND party_id = ? AND id != ?",
        req.opponent_id,
        party_id,
        user.id
    )
    .fetch_optional(&mut *tx)
    .await?;
    if opponent.is_none() {
        return Err(AppError::invalid("opponent_id", "not_a_member"));
    }
    let running = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM duels WHERE status != 'ended'
           AND ((challenger_id = ?1 AND opponent_id = ?2) OR (challenger_id = ?2 AND opponent_id = ?1))"#,
        user.id,
        req.opponent_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if running > 0 {
        return Err(AppError::conflict("duel_running"));
    }
    let gold = sqlx::query_scalar!("SELECT gold FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *tx)
        .await?;
    if gold < req.stake {
        return Err(AppError::conflict("not_enough_gold"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO duels (id, party_id, challenger_id, opponent_id, stake, days, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'open', ?)",
        id,
        party_id,
        user.id,
        req.opponent_id,
        req.stake,
        req.days,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = duel_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![req.opponent_id],
        push::Kind::Party,
        ("duel_id", id),
    );
    Ok((StatusCode::CREATED, axum::Json(body)))
}

/// An open duel of the party where `user_id` has the given role.
async fn open_duel(
    db: &mut SqliteConnection,
    party_id: &str,
    id: &str,
    user_id: &str,
    opponent: bool,
) -> AppResult<(String, String, i64, i64)> {
    let d = sqlx::query!(
        "SELECT challenger_id, opponent_id, stake, days FROM duels WHERE id = ? AND party_id = ? AND status = 'open'",
        id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .filter(|d| (if opponent { &d.opponent_id } else { &d.challenger_id }) == user_id)
    .ok_or_else(AppError::not_found)?;
    Ok((d.challenger_id, d.opponent_id, d.stake, d.days))
}

/// `POST /party/duels/{id}/accept`
async fn accept(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (challenger, opponent, stake, days) =
        open_duel(&mut tx, party_id, &id, &user.id, true).await?;
    spend(&mut tx, &opponent, stake).await?;
    spend(&mut tx, &challenger, stake).await?;
    let now = time::now();
    let (starts, ends) = (
        time::fmt(now),
        time::fmt(now + SignedDuration::from_hours(24 * days)),
    );
    sqlx::query!(
        "UPDATE duels SET status = 'running', starts_at = ?, ends_at = ? WHERE id = ?",
        starts,
        ends,
        id
    )
    .execute(&mut *tx)
    .await?;
    let data = json!({ "duel_id": id, "opponent_id": opponent, "stake": stake, "ends_at": ends });
    auth::add_activity(&mut tx, party_id, &challenger, "duel_started", None, data).await?;
    let body = duel_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(&state, vec![challenger], push::Kind::Party, ("duel_id", id));
    Ok(axum::Json(body))
}

/// `POST /party/duels/{id}/decline`
async fn decline(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    drop_open(&state, &user, &id, true).await
}

/// `DELETE /party/duels/{id}`
async fn withdraw(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<impl IntoResponse> {
    drop_open(&state, &user, &id, false).await
}

async fn drop_open(
    state: &AppState,
    user: &AuthUser,
    id: &str,
    opponent: bool,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_duel(&mut tx, party_id, id, &user.id, opponent).await?;
    sqlx::query!("DELETE FROM duels WHERE id = ?", id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Scheduler: settles the duels whose time is up.
pub async fn settle_duels(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let at = time::fmt(now);
    let due = sqlx::query!(
        r#"SELECT id, party_id, challenger_id, opponent_id, stake, starts_at AS "starts_at!", ends_at AS "ends_at!"
           FROM duels WHERE status = 'running' AND ends_at <= ?"#,
        at
    )
    .fetch_all(&state.db)
    .await?;
    for d in &due {
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        let a = duel_xp(&mut tx, &d.challenger_id, &d.starts_at, &d.ends_at).await?;
        let b = duel_xp(&mut tx, &d.opponent_id, &d.starts_at, &d.ends_at).await?;
        let (winner, loser) = match a.cmp(&b) {
            std::cmp::Ordering::Greater => (Some(&d.challenger_id), Some(&d.opponent_id)),
            std::cmp::Ordering::Less => (Some(&d.opponent_id), Some(&d.challenger_id)),
            std::cmp::Ordering::Equal => (None, None),
        };
        match winner {
            Some(w) => earn(&mut tx, w, 2 * d.stake).await?,
            None => {
                earn(&mut tx, &d.challenger_id, d.stake).await?;
                earn(&mut tx, &d.opponent_id, d.stake).await?;
            }
        }
        let done = sqlx::query!(
            "UPDATE duels SET status = 'ended', winner_id = ? WHERE id = ? AND status = 'running'",
            winner,
            d.id
        )
        .execute(&mut *tx)
        .await?
        .rows_affected();
        if done == 0 {
            continue; // settled meanwhile; the transaction is dropped
        }
        let data =
            json!({ "duel_id": d.id, "winner_id": winner, "loser_id": loser, "pot": 2 * d.stake });
        let activity = party_activity(&mut tx, &d.party_id, "duel_ended", data).await?;
        tx.commit().await?;
        let both = vec![d.challenger_id.clone(), d.opponent_id.clone()];
        push::notify(state, both, push::Kind::Party, ("activity_id", activity));
    }
    Ok(due.len())
}

// ---------- the adventure ----------

async fn adventure_json(
    state: &AppState,
    db: &mut SqliteConnection,
    user: &AuthUser,
) -> AppResult<Value> {
    let party_id = user.party()?;
    let tz = party_tz(db, party_id).await?;
    let now = time::now();
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *db)
        .await?;
    let ai = state.ai.enabled();
    current_chapter(db, party_id, ai).await?;
    let mut campaign = vec![];
    for c in sqlx::query!(
        "SELECT chapter, goal, progress, texts, status, completed_at FROM campaign_chapters
         WHERE party_id = ? ORDER BY chapter",
        party_id
    )
    .fetch_all(&mut *db)
    .await?
    {
        if c.status == "pending" {
            spawn_chapter(state, party_id, c.chapter);
        }
        let t = texts_for(&serde_json::from_str(&c.texts).unwrap_or_default(), &locale);
        campaign.push(json!({
            "chapter": c.chapter, "title": t["title"], "text": t["text"], "goal": c.goal,
            "progress": c.progress, "completed_at": c.completed_at, "texts_pending": c.status == "pending",
        }));
    }
    let event = active_event(db, party_id, &time::fmt(now))
        .await?
        .map(|(kind, starts_at, ends_at)| json!({ "kind": kind, "starts_at": starts_at, "ends_at": ends_at }));
    let ids = sqlx::query_scalar!(
        "SELECT id FROM (SELECT id, 0 AS ord, created_at FROM duels WHERE party_id = ?1 AND status != 'ended'
                         UNION ALL
                         SELECT id, 1, created_at FROM
                           (SELECT id, created_at FROM duels WHERE party_id = ?1 AND status = 'ended'
                            ORDER BY ends_at DESC LIMIT 10))
         ORDER BY ord, created_at DESC",
        party_id
    )
    .fetch_all(&mut *db)
    .await?;
    let mut duels = vec![];
    for id in ids {
        duels.push(duel_json(db, party_id, &id).await?);
    }
    Ok(json!({
        "season": season_json(db, party_id, &tz, now).await?,
        "campaign": campaign,
        "orders": orders_json(db, party_id, &tz, now).await?,
        "buildings": buildings_json(db, party_id).await?,
        "event": event,
        "duels": duels,
    }))
}

/// `GET /party/adventure`
async fn adventure(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let body = adventure_json(&state, &mut tx, &user).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seasons_follow_the_weather() {
        let d = |y, m, day| Date::new(y, m, day).unwrap();
        assert_eq!(
            season(d(2026, 1, 15)),
            (
                "2025-winter".into(),
                "winter",
                d(2025, 12, 1),
                d(2026, 2, 28)
            )
        );
        assert_eq!(season(d(2026, 12, 9)).0, "2026-winter");
        assert_eq!(season(d(2028, 2, 29)).3, d(2028, 2, 29));
        assert_eq!(
            season(d(2026, 6, 1)),
            (
                "2026-summer".into(),
                "summer",
                d(2026, 6, 1),
                d(2026, 8, 31)
            )
        );
    }

    #[test]
    fn orders_are_three_and_stable() {
        let a = pick_orders("party", "2026-W50");
        assert_eq!(a.len(), 3);
        assert_eq!(a, pick_orders("party", "2026-W50"));
        let mut unique = a.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 3);
        assert!(
            (1..20).any(|w| pick_orders("party", &format!("2026-W{w:02}")) != a),
            "orders change from week to week"
        );
    }

    #[test]
    fn chapters_validate() {
        assert!(validate_chapter(&json!({ "title": "One", "text": "Two" })).is_ok());
        assert!(validate_chapter(&json!({ "title": "a\nb", "text": "Two" })).is_err());
    }
}
