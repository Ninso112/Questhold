// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The household around quests (ADR 0016): steps, proof photos, time windows, dependencies,
//! templates, the maintenance catalogue, rooms, the shopping list and rest days.

use std::collections::BTreeSet;

use axum::{
    Router,
    body::Bytes,
    extract::{Path, State},
    http::{HeaderMap, StatusCode, header},
    response::IntoResponse,
    routing::{delete, get, put},
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    ai::image_type,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json},
    game, i18n, me, new_id, time,
};

pub const MAX_STEPS: usize = 20;
const MAX_TITLE: usize = 120;
const MAX_PHOTO: usize = 1024 * 1024;
const MAX_TEMPLATES: i64 = 100;
const MAX_ROOMS: i64 = 30;
const MAX_SHOPPING: i64 = 200;
const MAX_REST_DAYS: i32 = 60;
/// XP and gold for the first check of a shopping item, and the daily XP cap.
const ERRAND_XP: i64 = 2;
const ERRAND_GOLD: i64 = 1;
const ERRAND_XP_PER_DAY: i64 = 20;

/// `/party/…` routes of the household.
pub fn party_routes() -> Router<AppState> {
    Router::new()
        .route("/templates", get(list_templates).post(create_template))
        .route("/templates/{id}", delete(delete_template))
        .route("/rooms", get(list_rooms).post(create_room))
        .route("/rooms/{id}", put(update_room).delete(delete_room))
        .route("/shopping", get(list_shopping).post(add_shopping))
        .route("/shopping/checked", delete(clear_shopping))
        .route(
            "/shopping/{id}",
            put(check_shopping).delete(delete_shopping),
        )
}

/// `/quests/{quest_id}/…` routes of the household.
pub fn quest_routes() -> Router<AppState> {
    Router::new()
        .route("/{quest_id}/steps/{step_id}", put(check_step))
        .route(
            "/{quest_id}/photo",
            get(get_photo).put(put_photo).delete(delete_photo),
        )
}

pub fn me_routes() -> Router<AppState> {
    Router::new().route("/rest", put(set_rest).delete(end_rest))
}

fn text(field: &str, value: &str, max: usize) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::invalid(field, "empty"));
    }
    if value.chars().count() > max {
        return Err(AppError::invalid(field, "too_long"));
    }
    Ok(value.to_owned())
}

pub fn validate_steps(steps: &[String]) -> AppResult<Vec<String>> {
    if steps.len() > MAX_STEPS {
        return Err(AppError::invalid("steps", "too_many"));
    }
    steps.iter().map(|s| text("steps", s, MAX_TITLE)).collect()
}

// ---------- time windows ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowInput {
    start: String,
    end: String,
    days: Vec<u8>,
}

/// (start, end, weekday bits) of a valid window.
pub fn parse_window(w: &WindowInput) -> AppResult<(String, String, i64)> {
    if !time::valid_time(&w.start) || !time::valid_time(&w.end) || w.start == w.end {
        return Err(AppError::invalid("window", "invalid"));
    }
    if w.days.is_empty() || w.days.iter().any(|d| !(1..=7).contains(d)) {
        return Err(AppError::invalid("window", "invalid_days"));
    }
    let bits = w.days.iter().fold(0, |b, d| b | (1 << (d - 1)));
    Ok((w.start.clone(), w.end.clone(), bits))
}

fn window_json(start: Option<&str>, end: Option<&str>, days: Option<i64>) -> Value {
    match (start, end, days) {
        (Some(s), Some(e), Some(d)) => {
            let days: Vec<i64> = (1..=7).filter(|i| d & (1 << (i - 1)) != 0).collect();
            json!({ "start": s, "end": e, "days": days })
        }
        _ => Value::Null,
    }
}

/// Whether `now` lies in the window (party time zone); `end` before `start` spans midnight and
/// belongs to the day it started on.
fn in_window(start: &str, end: &str, days: i64, tz: &TimeZone, now: Timestamp) -> bool {
    let local = now.to_zoned_datetime(tz.clone());
    let hm = local.strftime("%H:%M").to_string();
    let weekday = |date: Date| i64::from(date.weekday().to_monday_one_offset());
    let on = |date: Date| days & (1 << (weekday(date) - 1)) != 0;
    if start < end {
        on(local.date()) && start <= hm.as_str() && hm.as_str() < end
    } else if hm.as_str() >= start {
        on(local.date())
    } else {
        hm.as_str() < end && local.date().yesterday().is_ok_and(on)
    }
}

// ---------- quest fields ----------

/// The household fields of a quest's JSON.
pub async fn quest_fields(
    conn: &mut SqliteConnection,
    quest_id: &str,
) -> AppResult<serde_json::Map<String, Value>> {
    let q = sqlx::query!(
        r#"SELECT q.room_id, q.window_start, q.window_end, q.window_days, p.time_zone,
                  (SELECT b.id FROM quests b WHERE b.id = q.blocked_by AND b.status = 'open') AS "blocked_by?: String"
           FROM quests q JOIN parties p ON p.id = q.party_id WHERE q.id = ?"#,
        quest_id
    )
    .fetch_one(&mut *conn)
    .await?;
    let tz = TimeZone::get(&q.time_zone).unwrap_or(TimeZone::UTC);
    let in_window = match (&q.window_start, &q.window_end, q.window_days) {
        (Some(s), Some(e), Some(d)) => in_window(s, e, d, &tz, time::now()),
        _ => true,
    };
    let steps: Vec<Value> = sqlx::query!(
        "SELECT id, title, done_by, done_at FROM quest_steps WHERE quest_id = ? ORDER BY position",
        quest_id
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|s| json!({ "id": s.id, "title": s.title, "done_by": s.done_by, "done_at": s.done_at }))
    .collect();
    let photo = sqlx::query!(
        "SELECT user_id, created_at FROM quest_photos WHERE quest_id = ?",
        quest_id
    )
    .fetch_optional(&mut *conn)
    .await?
    .map(|p| json!({ "user_id": p.user_id, "created_at": p.created_at }));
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
    map.insert("steps".into(), json!(steps));
    map.insert("photo".into(), json!(photo));
    Ok(map)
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
        completer_xp += (completer_xp / 10).max(1);
    }
    let mut out = vec![(completer.to_owned(), "completed", completer_xp)];
    let mut others: BTreeSet<String> = done.iter().cloned().collect();
    others.extend(helpers.iter().cloned());
    others.remove(completer);
    for other in others {
        let xp = if helpers.contains(&other) {
            base
        } else {
            share(&other)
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

async fn open_quest_tz(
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
struct StepCheck {
    done: bool,
}

async fn check_step(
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

// ---------- proof photos ----------

async fn get_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let p = sqlx::query!(
        "SELECT p.image, p.content_type FROM quest_photos p JOIN quests q ON q.id = p.quest_id
         WHERE p.quest_id = ? AND q.party_id = ?",
        quest_id,
        party_id
    )
    .fetch_optional(&state.db)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok((
        [
            (header::CONTENT_TYPE, p.content_type),
            (header::CACHE_CONTROL, "private, no-cache".to_owned()),
        ],
        p.image,
    ))
}

async fn put_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
    headers: HeaderMap,
    body: Bytes,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    if body.len() > MAX_PHOTO {
        return Err(AppError::new(StatusCode::PAYLOAD_TOO_LARGE, "too_large"));
    }
    let declared = headers
        .get(header::CONTENT_TYPE)
        .and_then(|v| v.to_str().ok())
        .unwrap_or_default();
    let kind = image_type(&body)
        .filter(|k| *k != "image/webp" && declared.starts_with(k))
        .ok_or_else(|| AppError::invalid("image", "not_jpeg_or_png"))?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_tz(&mut tx, party_id, &quest_id).await?;
    let (now, image) = (time::now_str(), body.to_vec());
    sqlx::query!(
        "INSERT INTO quest_photos (quest_id, user_id, image, content_type, created_at) VALUES (?, ?, ?, ?, ?)
         ON CONFLICT (quest_id) DO UPDATE SET user_id = excluded.user_id, image = excluded.image,
             content_type = excluded.content_type, created_at = excluded.created_at",
        quest_id,
        user.id,
        image,
        kind,
        now
    )
    .execute(&mut *tx)
    .await?;
    let quest = crate::quests::load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

async fn delete_photo(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    open_quest_tz(&mut tx, party_id, &quest_id).await?;
    sqlx::query!("DELETE FROM quest_photos WHERE quest_id = ?", quest_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- templates ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct TemplateInput {
    title: String,
    description: Option<String>,
    difficulty: String,
    room_id: Option<String>,
    #[serde(default)]
    steps: Vec<String>,
}

async fn templates(
    conn: &mut SqliteConnection,
    party_id: &str,
    only: Option<&str>,
) -> AppResult<Vec<Value>> {
    Ok(sqlx::query!(
        "SELECT id, title, description, difficulty, room_id, steps, created_by, created_at
         FROM quest_templates WHERE party_id = ?1 AND (?2 IS NULL OR id = ?2)
         ORDER BY title COLLATE NOCASE, id",
        party_id,
        only
    )
    .fetch_all(conn)
    .await?
    .into_iter()
    .map(|t| {
        let steps: Value = serde_json::from_str(&t.steps).unwrap_or_else(|_| json!([]));
        json!({
            "id": t.id, "title": t.title, "description": t.description, "difficulty": t.difficulty,
            "room_id": t.room_id, "steps": steps, "created_by": t.created_by, "created_at": t.created_at,
        })
    })
    .collect())
}

async fn list_templates(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    let items = templates(&mut conn, party_id, None).await?;
    Ok(axum::Json(json!({ "items": items })))
}

async fn create_template(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<TemplateInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let title = text("title", &req.title, MAX_TITLE)?;
    let description = req
        .description
        .as_deref()
        .map(str::trim)
        .filter(|d| !d.is_empty())
        .map(|d| text("description", d, 1000))
        .transpose()?;
    let difficulty = game::Difficulty::parse(&req.difficulty)
        .ok_or_else(|| AppError::invalid("difficulty", "invalid"))?
        .as_str();
    let steps = validate_steps(&req.steps)?;
    let steps_json = serde_json::to_string(&steps).expect("strings");
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    check_room(&mut tx, party_id, req.room_id.as_deref()).await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM quest_templates WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_TEMPLATES {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO quest_templates (id, party_id, title, description, difficulty, room_id, steps, created_by, created_at)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        title,
        description,
        difficulty,
        req.room_id,
        steps_json,
        user.id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = templates(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(body)))
}

async fn delete_template(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let done = sqlx::query!(
        "DELETE FROM quest_templates WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---------- maintenance catalogue ----------

struct Maintenance {
    key: &'static str,
    emoji: &'static str,
    difficulty: &'static str,
    rrule: &'static str,
}

const MAINTENANCE: &[Maintenance] = &[
    Maintenance {
        key: "descale_kettle",
        emoji: "🫖",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "descale_coffee",
        emoji: "☕",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "washer_filter",
        emoji: "🧺",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=2",
    },
    Maintenance {
        key: "washer_hot_wash",
        emoji: "🌡️",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "dishwasher_filter",
        emoji: "🍽️",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "fridge_defrost",
        emoji: "🧊",
        difficulty: "hard",
        rrule: "FREQ=MONTHLY;INTERVAL=6",
    },
    Maintenance {
        key: "hood_filter",
        emoji: "🍳",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "smoke_alarms",
        emoji: "🚨",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
    Maintenance {
        key: "vacuum_filter",
        emoji: "🧹",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "drains",
        emoji: "🚿",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "radiators",
        emoji: "♨️",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
    Maintenance {
        key: "windows",
        emoji: "🪟",
        difficulty: "hard",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "mattress",
        emoji: "🛏️",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=6",
    },
    Maintenance {
        key: "plants_repot",
        emoji: "🪴",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
];

pub async fn maintenance(headers: HeaderMap) -> impl IntoResponse {
    let lang = i18n::negotiate(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    );
    let items: Vec<Value> = MAINTENANCE
        .iter()
        .map(|m| {
            let id = format!("maintenance-{}", m.key.replace('_', "-"));
            json!({
                "key": m.key, "emoji": m.emoji, "difficulty": m.difficulty, "rrule": m.rrule,
                "title": i18n::message(lang, &id),
                "description": i18n::message(lang, &format!("{id}-desc")),
            })
        })
        .collect();
    axum::Json(json!({ "items": items }))
}

// ---------- rooms ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RoomInput {
    name: String,
    emoji: String,
}

fn room_state(days: i64) -> &'static str {
    match days {
        ..=2 => "tidy",
        3..=6 => "dusty",
        7..=13 => "overgrown",
        _ => "wild",
    }
}

async fn rooms(
    conn: &mut SqliteConnection,
    party_id: &str,
    only: Option<&str>,
) -> AppResult<Vec<Value>> {
    let rows = sqlx::query!(
        r#"SELECT r.id, r.name, r.emoji, r.created_at,
                  (SELECT MAX(c.completed_at) FROM quests q JOIN quest_completions c ON c.quest_id = q.id
                   WHERE q.room_id = r.id) AS "last_done_at?: String"
           FROM rooms r WHERE r.party_id = ?1 AND (?2 IS NULL OR r.id = ?2)
           ORDER BY r.name COLLATE NOCASE, r.id"#,
        party_id,
        only
    )
    .fetch_all(conn)
    .await?;
    let now = time::now();
    Ok(rows
        .into_iter()
        .map(|r| {
            let since = r.last_done_at.as_deref().unwrap_or(&r.created_at);
            let days = since
                .parse::<Timestamp>()
                .map_or(0, |t| (now - t).as_hours() / 24);
            json!({
                "id": r.id, "name": r.name, "emoji": r.emoji, "last_done_at": r.last_done_at,
                "state": room_state(days),
            })
        })
        .collect())
}

async fn list_rooms(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(
        json!({ "items": rooms(&mut conn, party_id, None).await? }),
    ))
}

fn room_input(req: &RoomInput) -> AppResult<(String, String)> {
    Ok((text("name", &req.name, 40)?, text("emoji", &req.emoji, 16)?))
}

async fn create_room(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<RoomInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let (name, emoji) = room_input(&req)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM rooms WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_ROOMS {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO rooms (id, party_id, name, emoji, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        name,
        emoji,
        now
    )
    .execute(&mut *tx)
    .await?;
    let room = rooms(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(room)))
}

async fn update_room(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<RoomInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let (name, emoji) = room_input(&req)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let done = sqlx::query!(
        "UPDATE rooms SET name = ?, emoji = ? WHERE id = ? AND party_id = ?",
        name,
        emoji,
        id,
        party_id
    )
    .execute(&mut *tx)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    let room = rooms(&mut tx, party_id, Some(&id)).await?.remove(0);
    tx.commit().await?;
    Ok(axum::Json(room))
}

async fn delete_room(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let done = sqlx::query!(
        "DELETE FROM rooms WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

// ---------- shopping list ----------

async fn shopping_item(conn: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    let i = sqlx::query!(
        "SELECT id, name, added_by, checked_by, checked_at, created_at FROM shopping_items
         WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok(json!({
        "id": i.id, "name": i.name, "added_by": i.added_by, "checked_by": i.checked_by,
        "checked_at": i.checked_at, "created_at": i.created_at,
    }))
}

async fn list_shopping(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let items: Vec<Value> = sqlx::query!(
        "SELECT id, name, added_by, checked_by, checked_at, created_at FROM shopping_items
         WHERE party_id = ? ORDER BY checked_at IS NOT NULL, created_at, id",
        party_id
    )
    .fetch_all(&state.db)
    .await?
    .into_iter()
    .map(|i| {
        json!({
            "id": i.id, "name": i.name, "added_by": i.added_by, "checked_by": i.checked_by,
            "checked_at": i.checked_at, "created_at": i.created_at,
        })
    })
    .collect();
    Ok(axum::Json(json!({ "items": items })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShoppingInput {
    name: String,
}

async fn add_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<ShoppingInput>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let name = text("name", &req.name, 80)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let count = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM shopping_items WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *tx)
    .await?;
    if count >= MAX_SHOPPING {
        return Err(AppError::conflict("too_many"));
    }
    let (id, now) = (new_id(), time::now_str());
    sqlx::query!(
        "INSERT INTO shopping_items (id, party_id, name, added_by, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        party_id,
        name,
        user.id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let item = shopping_item(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    Ok((StatusCode::CREATED, axum::Json(item)))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct ShoppingCheck {
    checked: bool,
}

async fn check_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
    Json(req): Json<ShoppingCheck>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let item = sqlx::query!(
        r#"SELECT rewarded AS "rewarded: bool", checked_at FROM shopping_items WHERE id = ? AND party_id = ?"#,
        id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    let now = time::now_str();
    if req.checked && item.checked_at.is_none() {
        sqlx::query!(
            "UPDATE shopping_items SET checked_by = ?, checked_at = ?, rewarded = 1 WHERE id = ?",
            user.id,
            now,
            id
        )
        .execute(&mut *tx)
        .await?;
        if !item.rewarded {
            errand(&mut tx, party_id, &user.id, &now).await?;
        }
    } else if !req.checked {
        sqlx::query!(
            "UPDATE shopping_items SET checked_by = NULL, checked_at = NULL WHERE id = ?",
            id
        )
        .execute(&mut *tx)
        .await?;
    }
    let body = shopping_item(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

/// The small XP and gold of an errand, within the daily cap.
async fn errand(
    conn: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    now: &str,
) -> AppResult<()> {
    let day = format!("{}%", &now[..10]);
    let today = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(amount), 0) AS "xp!: i64" FROM xp_awards
           WHERE user_id = ? AND reason = 'errand' AND created_at LIKE ?"#,
        user_id,
        day
    )
    .fetch_one(&mut *conn)
    .await?;
    if today >= ERRAND_XP_PER_DAY {
        return Ok(());
    }
    let xp_before = sqlx::query_scalar!("SELECT xp FROM users WHERE id = ?", user_id)
        .fetch_one(&mut *conn)
        .await?;
    let xp_after = xp_before + ERRAND_XP;
    let (before, after) = (game::level_for_xp(xp_before), game::level_for_xp(xp_after));
    sqlx::query!(
        "UPDATE users SET xp = ?, gold = gold + ? WHERE id = ?",
        xp_after,
        ERRAND_GOLD,
        user_id
    )
    .execute(&mut *conn)
    .await?;
    let id = new_id();
    sqlx::query!(
        "INSERT INTO xp_awards (id, user_id, quest_id, reason, amount, level_before, level_after, created_at)
         VALUES (?, ?, NULL, 'errand', ?, ?, ?, ?)",
        id,
        user_id,
        ERRAND_XP,
        before,
        after,
        now
    )
    .execute(&mut *conn)
    .await?;
    if after > before {
        let data = json!({ "level": after, "title_key": game::title_key(after) });
        auth::add_activity(conn, party_id, user_id, "level_up", None, data).await?;
    }
    Ok(())
}

async fn delete_shopping(
    State(state): State<AppState>,
    user: AuthUser,
    Path(id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let done = sqlx::query!(
        "DELETE FROM shopping_items WHERE id = ? AND party_id = ?",
        id,
        party_id
    )
    .execute(&state.db)
    .await?;
    if done.rows_affected() == 0 {
        return Err(AppError::not_found());
    }
    Ok(StatusCode::NO_CONTENT)
}

async fn clear_shopping(State(state): State<AppState>, user: AuthUser) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    sqlx::query!(
        "DELETE FROM shopping_items WHERE party_id = ? AND checked_at IS NOT NULL",
        party_id
    )
    .execute(&state.db)
    .await?;
    Ok(StatusCode::NO_CONTENT)
}

// ---------- rest days ----------

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RestInput {
    from: String,
    until: String,
}

async fn user_today(conn: &mut SqliteConnection, user_id: &str) -> AppResult<Date> {
    let tz = sqlx::query_scalar!(
        "SELECT p.time_zone FROM users u JOIN parties p ON p.id = u.party_id WHERE u.id = ?",
        user_id
    )
    .fetch_optional(conn)
    .await?
    .ok_or_else(|| AppError::new(StatusCode::NOT_FOUND, "no_party"))?;
    let tz = TimeZone::get(&tz).unwrap_or(TimeZone::UTC);
    Ok(time::now().to_zoned_datetime(tz).date())
}

/// The current or next rest of a user, as `{from, until}`.
pub async fn current_rest(conn: &mut SqliteConnection, user_id: &str) -> AppResult<Value> {
    let Ok(today) = user_today(conn, user_id).await else {
        return Ok(Value::Null);
    };
    let today = today.to_string();
    Ok(sqlx::query!(
        "SELECT from_date, until_date FROM rests WHERE user_id = ? AND until_date >= ?
         ORDER BY from_date LIMIT 1",
        user_id,
        today
    )
    .fetch_optional(conn)
    .await?
    .map_or(
        Value::Null,
        |r| json!({ "from": r.from_date, "until": r.until_date }),
    ))
}

/// All rest days of a user up to `until`, for the day streak.
pub async fn rest_days(
    conn: &mut SqliteConnection,
    user_id: &str,
    until: Date,
) -> AppResult<Vec<Date>> {
    let rows = sqlx::query!(
        "SELECT from_date, until_date FROM rests WHERE user_id = ?",
        user_id
    )
    .fetch_all(conn)
    .await?;
    let mut days = Vec::new();
    for r in rows {
        let (Ok(mut day), Ok(end)) = (r.from_date.parse::<Date>(), r.until_date.parse::<Date>())
        else {
            continue;
        };
        while day <= end.min(until) {
            days.push(day);
            let Ok(next) = day.tomorrow() else { break };
            day = next;
        }
    }
    Ok(days)
}

async fn set_rest(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<RestInput>,
) -> AppResult<impl IntoResponse> {
    user.party()?;
    let (from, until) = match (req.from.parse::<Date>(), req.until.parse::<Date>()) {
        (Ok(f), Ok(u)) if time::valid_date(&req.from) && time::valid_date(&req.until) => (f, u),
        _ => return Err(AppError::invalid("from", "invalid")),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let today = user_today(&mut tx, &user.id).await?;
    if from < today {
        return Err(AppError::invalid("from", "past"));
    }
    if until < from || (until - from).get_days() >= MAX_REST_DAYS {
        return Err(AppError::invalid("until", "invalid"));
    }
    // The new rest replaces any that has not ended yet; an ongoing one keeps its past days.
    let (today_s, yesterday) = (
        today.to_string(),
        today.yesterday().unwrap_or(today).to_string(),
    );
    sqlx::query!(
        "DELETE FROM rests WHERE user_id = ? AND from_date >= ?",
        user.id,
        today_s
    )
    .execute(&mut *tx)
    .await?;
    sqlx::query!(
        "UPDATE rests SET until_date = ? WHERE user_id = ? AND until_date >= ?",
        yesterday,
        user.id,
        today_s
    )
    .execute(&mut *tx)
    .await?;
    let (id, now, from_s, until_s) = (
        new_id(),
        time::now_str(),
        from.to_string(),
        until.to_string(),
    );
    sqlx::query!(
        "INSERT INTO rests (id, user_id, from_date, until_date, created_at) VALUES (?, ?, ?, ?, ?)",
        id,
        user.id,
        from_s,
        until_s,
        now
    )
    .execute(&mut *tx)
    .await?;
    let body = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

async fn end_rest(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if let Ok(today) = user_today(&mut tx, &user.id).await {
        let (today_s, yesterday) = (
            today.to_string(),
            today.yesterday().unwrap_or(today).to_string(),
        );
        sqlx::query!(
            "DELETE FROM rests WHERE user_id = ? AND from_date >= ?",
            user.id,
            today_s
        )
        .execute(&mut *tx)
        .await?;
        sqlx::query!(
            "UPDATE rests SET until_date = ? WHERE user_id = ? AND until_date >= ?",
            yesterday,
            user.id,
            today_s
        )
        .execute(&mut *tx)
        .await?;
    }
    let body = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_span_midnight_and_weekdays() {
        let tz = TimeZone::UTC;
        // 2026-12-07 is a Monday.
        let at = |s: &str| s.parse::<Timestamp>().unwrap();
        let mondays = 1;
        assert!(in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-07T07:00:00Z")
        ));
        assert!(!in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-07T10:00:00Z")
        ));
        assert!(!in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-08T07:00:00Z")
        ));
        // Monday night until Tuesday 02:00 belongs to Monday.
        assert!(in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-07T23:00:00Z")
        ));
        assert!(in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-08T01:00:00Z")
        ));
        assert!(!in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-08T23:00:00Z")
        ));
    }

    #[test]
    fn rooms_grow_wild() {
        assert_eq!(
            [0, 3, 7, 14].map(room_state),
            ["tidy", "dusty", "overgrown", "wild"]
        );
    }

    #[test]
    fn maintenance_is_translated() {
        for m in MAINTENANCE {
            for lang in i18n::languages() {
                let id = format!("maintenance-{}", m.key.replace('_', "-"));
                assert_ne!(i18n::message(&lang, &id), id, "{lang} {id}");
                assert_ne!(
                    i18n::message(&lang, &format!("{id}-desc")),
                    format!("{id}-desc")
                );
            }
            assert!(
                crate::recurrence::Rule::parse(m.rrule).is_ok(),
                "{}",
                m.rrule
            );
        }
    }
}
