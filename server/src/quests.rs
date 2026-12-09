// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! `/quests` and `/feed`. Completion rules: ADR 0005.

use std::collections::HashMap;

use axum::{
    Router,
    extract::{Path, State},
    http::StatusCode,
    response::{IntoResponse, Response},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::{Sqlite, SqliteConnection, Transaction};

use crate::{
    AppState, activity,
    auth::AuthUser,
    award::{self, Award},
    error::{AppError, AppResult, Json, OptionalJson, Query},
    features::{Feature, Features},
    game::{self, Difficulty},
    household::{self, WindowInput},
    me::nullable,
    new_id,
    paging::{check_limit, decode_cursor, encode_cursor, page},
    push,
    recurrence::Rule,
    series, time,
};

/// Sort key for quests without a due date, so they come last.
const NO_DUE: &str = "9999-12-31T23:59:59Z";

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/", get(list_quests).post(create_quest))
        .route(
            "/{quest_id}",
            get(get_quest).patch(update_quest).delete(delete_quest),
        )
        .route(
            "/{quest_id}/accept",
            post(accept_quest).delete(unaccept_quest),
        )
        .route("/{quest_id}/complete", post(complete_quest))
        .route(
            "/{quest_id}/bounty",
            post(crate::rewards::add_bounty).delete(crate::rewards::withdraw_bounty),
        )
}

pub fn feed_routes() -> Router<AppState> {
    Router::new().route("/", get(get_feed))
}

// ---------- loading ----------

/// The completion of each completed quest, by quest id; `ids` is a JSON array of quest ids.
async fn completions(
    conn: &mut SqliteConnection,
    ids: &str,
    bounties: &HashMap<String, i64>,
) -> AppResult<HashMap<String, Value>> {
    let mut awards: HashMap<String, Vec<Value>> = HashMap::new();
    for a in sqlx::query!(
        r#"SELECT quest_id AS "quest_id!", user_id, reason, amount, level_before, level_after
           FROM xp_awards WHERE quest_id IN (SELECT value FROM json_each(?))
           ORDER BY quest_id, reason = 'helped', created_at, id"#,
        ids
    )
    .fetch_all(&mut *conn)
    .await?
    {
        awards.entry(a.quest_id).or_default().push(json!({
            "user_id": a.user_id, "reason": a.reason, "amount": a.amount,
            "gold": a.amount,
            "level_before": a.level_before, "level_after": a.level_after,
        }));
    }
    Ok(sqlx::query!(
        "SELECT quest_id, completed_by, completed_at FROM quest_completions
         WHERE quest_id IN (SELECT value FROM json_each(?))",
        ids
    )
    .fetch_all(&mut *conn)
    .await?
    .into_iter()
    .map(|c| {
        let completion = json!({
            "quest_id": c.quest_id,
            "completed_by": c.completed_by,
            "completed_at": c.completed_at,
            "awards": awards.remove(&c.quest_id).unwrap_or_default(),
            "bounty": bounties.get(&c.quest_id).copied().unwrap_or(0),
        });
        (c.quest_id, completion)
    })
    .collect())
}

/// The bounty stakes of each quest, largest first, by quest id.
async fn stakes(conn: &mut SqliteConnection, ids: &str) -> AppResult<HashMap<String, Vec<Value>>> {
    let mut stakes: HashMap<String, Vec<Value>> = HashMap::new();
    for b in sqlx::query!(
        "SELECT quest_id, user_id, amount FROM bounties
         WHERE quest_id IN (SELECT value FROM json_each(?)) ORDER BY quest_id, amount DESC, user_id",
        ids
    )
    .fetch_all(&mut *conn)
    .await?
    {
        stakes
            .entry(b.quest_id)
            .or_default()
            .push(json!({ "user_id": b.user_id, "amount": b.amount }));
    }
    Ok(stakes)
}

async fn completion_json(conn: &mut SqliteConnection, quest_id: &str) -> AppResult<Option<Value>> {
    let ids = json!([quest_id]).to_string();
    let total = crate::rewards::bounty_of(conn, quest_id).await?;
    let bounties = HashMap::from([(quest_id.to_owned(), total)]);
    Ok(completions(conn, &ids, &bounties).await?.remove(quest_id))
}

/// Full quest JSON, or 404 if it does not exist in this party.
pub(crate) async fn load_quest(
    conn: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
) -> AppResult<Value> {
    load_quests(conn, party_id, &[quest_id.to_owned()])
        .await?
        .pop()
        .ok_or_else(AppError::not_found)
}

/// Full JSON of the party's quests among `ids`, in that order, in a fixed number of queries
/// (audit P1). Ids of other parties are left out.
pub(crate) async fn load_quests(
    conn: &mut SqliteConnection,
    party_id: &str,
    ids: &[String],
) -> AppResult<Vec<Value>> {
    let ids_json = json!(ids).to_string();
    let rows = sqlx::query!(
        r#"SELECT q.id, q.title, q.description, q.difficulty, q.xp_reward, q.assignee_id, q.accepted_by,
                  q.due_date, q.due_time, q.due_at, q.status, q.story_status, q.story_title, q.story_text,
                  q.completion_story, q.story_locale, q.created_by, q.created_at, q.updated_at, q.series_id,
                  q.style_preset, q.cursed_at, q.category,
                  s.rrule AS "rrule?", s.active AS "active?", s.streak AS "streak?", s.best_streak AS "best_streak?"
           FROM quests q LEFT JOIN quest_series s ON s.id = q.series_id
           WHERE q.party_id = ? AND q.id IN (SELECT value FROM json_each(?))"#,
        party_id,
        ids_json
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut household = household::quest_fields(conn, &ids_json).await?;
    let mut stakes = stakes(conn, &ids_json).await?;
    let bounties: HashMap<String, i64> = stakes
        .iter()
        .map(|(id, s)| {
            (
                id.clone(),
                s.iter().filter_map(|b| b["amount"].as_i64()).sum(),
            )
        })
        .collect();
    let mut completions = completions(conn, &ids_json, &bounties).await?;
    let mut quests: HashMap<String, Value> = rows
        .into_iter()
        .map(|q| {
            let story = match (&q.story_title, &q.story_text) {
                (Some(title), Some(text)) if q.story_status != "pending" => json!({
                    "title": title, "text": text, "completion_text": q.completion_story,
                    "locale": q.story_locale,
                }),
                _ => Value::Null,
            };
            let mut quest = json!({
                "id": q.id,
                "title": q.title,
                "description": q.description,
                "difficulty": q.difficulty,
                "xp_reward": q.xp_reward,
                "xp_award": game::award_xp(q.xp_reward, q.cursed_at.is_some()),
                "cursed_at": q.cursed_at,
                "category": q.category,
                "style_preset": q.style_preset,
                "bounty": {
                    "total": bounties.get(&q.id).copied().unwrap_or(0),
                    "stakes": stakes.remove(&q.id).unwrap_or_default(),
                },
                "assignee_id": q.assignee_id,
                "accepted_by": q.accepted_by,
                "due_date": q.due_date,
                "due_time": q.due_time,
                "due_at": q.due_at,
                "status": q.status,
                "story_status": q.story_status,
                "story": story,
                "series_id": q.series_id,
                "recurrence": match (q.rrule, q.active) {
                    (Some(rrule), Some(1)) => json!({ "rrule": rrule, "streak": q.streak, "best_streak": q.best_streak }),
                    _ => Value::Null,
                },
                "completion": completions.remove(&q.id),
                "created_by": q.created_by,
                "created_at": q.created_at,
                "updated_at": q.updated_at,
            });
            if let Some(fields) = household.remove(&q.id) {
                quest.as_object_mut().expect("object").extend(fields);
            }
            (q.id, quest)
        })
        .collect();
    Ok(ids.iter().filter_map(|id| quests.remove(id)).collect())
}

// ---------- validation ----------

/// A quest's own narrative preset: it must exist, and the creator must have reached the level.
async fn check_style_preset(
    state: &AppState,
    db: &mut sqlx::SqliteConnection,
    user_id: &str,
    preset: Option<&str>,
) -> AppResult<()> {
    let Some(preset) = preset else {
        return Ok(());
    };
    if !state.styles.presets.contains_key(preset) {
        return Err(AppError::invalid("style_preset", "unknown"));
    }
    let xp = sqlx::query_scalar!("SELECT xp FROM users WHERE id = ?", user_id)
        .fetch_one(db)
        .await?;
    if game::level_for_xp(xp) < game::QUEST_STYLE_LEVEL {
        return Err(AppError::conflict("level_too_low"));
    }
    Ok(())
}

fn validate_title(title: &str) -> AppResult<String> {
    let title = title.trim();
    if title.is_empty() || title.chars().count() > 120 {
        return Err(AppError::invalid("title", "invalid_length"));
    }
    Ok(title.to_owned())
}

fn validate_description(description: Option<&str>) -> AppResult<Option<String>> {
    let description = description.map(str::trim).filter(|d| !d.is_empty());
    if description.is_some_and(|d| d.chars().count() > 1000) {
        return Err(AppError::invalid("description", "too_long"));
    }
    Ok(description.map(str::to_owned))
}

fn parse_difficulty(s: &str) -> AppResult<Difficulty> {
    Difficulty::parse(s).ok_or_else(|| AppError::invalid("difficulty", "invalid"))
}

fn validate_due(date: Option<&str>, time_of_day: Option<&str>) -> AppResult<()> {
    if date.is_some_and(|d| !time::valid_date(d)) {
        return Err(AppError::invalid("due_date", "invalid"));
    }
    if let Some(t) = time_of_day {
        if !time::valid_time(t) {
            return Err(AppError::invalid("due_time", "invalid"));
        }
        if date.is_none() {
            return Err(AppError::invalid("due_time", "requires_due_date"));
        }
    }
    Ok(())
}

async fn party_time_zone(tx: &mut Transaction<'_, Sqlite>, party_id: &str) -> AppResult<String> {
    Ok(
        sqlx::query_scalar!("SELECT time_zone FROM parties WHERE id = ?", party_id)
            .fetch_one(&mut **tx)
            .await?,
    )
}

// ---------- handlers ----------

#[derive(Deserialize)]
struct ListQuery {
    status: Option<String>,
    assignee: Option<String>,
    limit: Option<i64>,
    cursor: Option<String>,
}

async fn list_quests(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let limit = check_limit(q.limit)?;
    let fetch = limit + 1;
    let assignee = q.assignee.as_deref();
    let rows: Vec<(String, String)> = match q.status.as_deref().unwrap_or("open") {
        "open" => {
            let (key, id) = q
                .cursor
                .as_deref()
                .map(decode_cursor)
                .transpose()?
                .unwrap_or_default();
            sqlx::query!(
                r#"SELECT id, COALESCE(due_at, ?1) AS "sort_key!: String" FROM quests
                   WHERE party_id = ?2 AND status = 'open'
                     AND NOT EXISTS (SELECT 1 FROM quests b WHERE b.id = quests.blocked_by AND b.status = 'open')
                     AND (?3 IS NULL OR (?3 = 'everyone' AND assignee_id IS NULL)
                          OR (?3 = 'me' AND (assignee_id IS NULL OR assignee_id = ?4)) OR assignee_id = ?3)
                     AND (COALESCE(due_at, ?1), id) > (?5, ?6)
                   ORDER BY 2, id LIMIT ?7"#,
                NO_DUE,
                party_id,
                assignee,
                user.id,
                key,
                id,
                fetch
            )
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .map(|r| (r.id, r.sort_key))
            .collect()
        }
        "completed" => {
            let (key, id) = q
                .cursor
                .as_deref()
                .map(decode_cursor)
                .transpose()?
                .unwrap_or(("~".into(), "~".into()));
            sqlx::query!(
                r#"SELECT q.id, c.completed_at AS "sort_key!: String" FROM quests q
                   JOIN quest_completions c ON c.quest_id = q.id
                   WHERE q.party_id = ?1 AND q.status = 'completed'
                     AND (?2 IS NULL OR (?2 = 'everyone' AND q.assignee_id IS NULL)
                          OR (?2 = 'me' AND (q.assignee_id IS NULL OR q.assignee_id = ?3)) OR q.assignee_id = ?2)
                     AND (c.completed_at, q.id) < (?4, ?5)
                   ORDER BY c.completed_at DESC, q.id DESC LIMIT ?6"#,
                party_id,
                assignee,
                user.id,
                key,
                id,
                fetch
            )
            .fetch_all(&state.db)
            .await?
            .into_iter()
            .map(|r| (r.id, r.sort_key))
            .collect()
        }
        _ => return Err(AppError::invalid("status", "invalid")),
    };
    let (rows, next_cursor) = page(rows, limit, |(id, key)| encode_cursor(key, id));
    let mut conn = state.db.acquire().await?;
    let ids: Vec<String> = rows.into_iter().map(|(id, _)| id).collect();
    let items = load_quests(&mut conn, party_id, &ids).await?;
    Ok(axum::Json(
        json!({ "items": items, "next_cursor": next_cursor }),
    ))
}

#[derive(Deserialize)]
struct QuestCreate {
    title: String,
    description: Option<String>,
    difficulty: String,
    assignee_id: Option<String>,
    due_date: Option<String>,
    due_time: Option<String>,
    recurrence: Option<RecurrenceInput>,
    style_preset: Option<String>,
    room_id: Option<String>,
    blocked_by: Option<String>,
    window: Option<WindowInput>,
    steps: Option<Vec<String>>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RecurrenceInput {
    rrule: String,
}

/// Parses a recurrence; it needs a due date (the first occurrence).
fn parse_recurrence(input: &RecurrenceInput, due_date: Option<&str>) -> AppResult<Rule> {
    if due_date.is_none() {
        return Err(AppError::invalid("recurrence", "requires_due_date"));
    }
    Rule::parse(&input.rrule).map_err(|reason| AppError::invalid("recurrence", reason))
}

/// The first occurrence on or after `due_date` (a weekly rule may skip the given day).
fn first_occurrence(rule: &Rule, due_date: &str) -> String {
    due_date
        .parse()
        .map_or_else(|_| due_date.to_owned(), |d| rule.first(d).to_string())
}

async fn create_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<QuestCreate>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let title = validate_title(&req.title)?;
    let description = validate_description(req.description.as_deref())?;
    let difficulty = parse_difficulty(&req.difficulty)?;
    validate_due(req.due_date.as_deref(), req.due_time.as_deref())?;
    let steps = household::validate_steps(req.steps.as_deref().unwrap_or_default())?;
    let window = req
        .window
        .as_ref()
        .map(household::parse_window)
        .transpose()?;
    let (window_start, window_end, window_days) =
        window.map_or((None, None, None), |(s, e, d)| (Some(s), Some(e), Some(d)));
    let rule = req
        .recurrence
        .as_ref()
        .map(|r| parse_recurrence(r, req.due_date.as_deref()))
        .transpose()?;
    let due_date = match (&rule, &req.due_date) {
        (Some(rule), Some(date)) => Some(first_occurrence(rule, date)),
        _ => req.due_date.clone(),
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if let Some(assignee) = &req.assignee_id
        && !crate::party::is_member(&mut tx, party_id, assignee).await?
    {
        return Err(AppError::invalid("assignee_id", "not_a_member"));
    }
    check_style_preset(&state, &mut tx, &user.id, req.style_preset.as_deref()).await?;
    household::check_room(&mut tx, party_id, req.room_id.as_deref()).await?;
    household::check_blocker(&mut tx, party_id, "", req.blocked_by.as_deref()).await?;
    let tz = party_time_zone(&mut tx, party_id).await?;
    let due_at = due_date
        .as_deref()
        .and_then(|d| time::due_at(d, req.due_time.as_deref(), &tz));
    let series_id = match (&rule, &due_date) {
        (Some(rule), Some(start)) => Some(series::create(&mut tx, party_id, rule, start).await?),
        _ => None,
    };
    let id = new_id();
    let now = time::now_str();
    let xp_reward = difficulty.xp_range().2;
    let difficulty = difficulty.as_str();
    sqlx::query!(
        "INSERT INTO quests (id, party_id, series_id, created_by, title, description, difficulty, xp_reward,
                             assignee_id, due_date, due_time, due_at, status, story_status, created_at, updated_at,
                             style_preset, room_id, blocked_by, window_start, window_end, window_days)
         VALUES (?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, ?, 'open', 'pending', ?, ?, ?, ?, ?, ?, ?, ?)",
        id,
        party_id,
        series_id,
        user.id,
        title,
        description,
        difficulty,
        xp_reward,
        req.assignee_id,
        due_date,
        req.due_time,
        due_at,
        now,
        now,
        req.style_preset,
        req.room_id,
        req.blocked_by,
        window_start,
        window_end,
        window_days
    )
    .execute(&mut *tx)
    .await?;
    household::set_steps(&mut tx, &id, &steps).await?;
    activity::add(
        &mut tx,
        party_id,
        Some(&user.id),
        "quest_created",
        Some(&id),
        json!({ "title": title, "story_title": null }),
    )
    .await?;
    let quest = load_quest(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    notify_assigned(&state, party_id, &user.id, req.assignee_id.as_deref(), &id).await?;
    crate::story::spawn(&state, id);
    Ok((StatusCode::CREATED, axum::Json(quest)))
}

async fn get_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(
        load_quest(&mut conn, party_id, &quest_id).await?,
    ))
}

#[derive(Deserialize)]
struct QuestUpdate {
    title: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    description: Option<Option<String>>,
    difficulty: Option<String>,
    #[serde(default, deserialize_with = "nullable")]
    assignee_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    due_date: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    due_time: Option<Option<String>>,
    /// `null` ends the series; an object starts or changes it.
    #[serde(default, deserialize_with = "nullable")]
    recurrence: Option<Option<RecurrenceInput>>,
    #[serde(default, deserialize_with = "nullable")]
    style_preset: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    room_id: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    blocked_by: Option<Option<String>>,
    #[serde(default, deserialize_with = "nullable")]
    window: Option<Option<WindowInput>>,
    steps: Option<Vec<String>>,
}

/// Loads an open quest for changing it; 404 if missing, 409 if completed.
async fn open_quest(
    tx: &mut Transaction<'_, Sqlite>,
    party_id: &str,
    quest_id: &str,
) -> AppResult<OpenQuest> {
    let q = sqlx::query_as!(
        OpenQuest,
        r#"SELECT q.title, q.description, q.difficulty, q.xp_reward, q.assignee_id, q.accepted_by, q.due_date,
                  q.due_time, q.status, q.style_preset, s.id AS "series_id?"
           FROM quests q LEFT JOIN quest_series s ON s.id = q.series_id AND s.active = 1
           WHERE q.id = ? AND q.party_id = ?"#,
        quest_id,
        party_id
    )
    .fetch_optional(&mut **tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if q.status != "open" {
        return Err(AppError::conflict("quest_already_completed"));
    }
    Ok(q)
}

struct OpenQuest {
    style_preset: Option<String>,
    title: String,
    description: Option<String>,
    difficulty: String,
    xp_reward: i64,
    assignee_id: Option<String>,
    accepted_by: Option<String>,
    due_date: Option<String>,
    due_time: Option<String>,
    status: String,
    /// The active series this quest is the current occurrence of.
    series_id: Option<String>,
}

async fn update_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
    Json(req): Json<QuestUpdate>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let empty = req.title.is_none()
        && req.description.is_none()
        && req.difficulty.is_none()
        && req.assignee_id.is_none()
        && req.due_date.is_none()
        && req.due_time.is_none()
        && req.recurrence.is_none()
        && req.style_preset.is_none()
        && req.room_id.is_none()
        && req.blocked_by.is_none()
        && req.window.is_none()
        && req.steps.is_none();
    if empty {
        return Err(AppError::invalid("body", "empty"));
    }
    let steps = req
        .steps
        .as_deref()
        .map(household::validate_steps)
        .transpose()?;
    let window = match &req.window {
        Some(Some(w)) => Some(Some(household::parse_window(w)?)),
        Some(None) => Some(None),
        None => None,
    };
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let q = open_quest(&mut tx, party_id, &quest_id).await?;
    if let Some(room) = &req.room_id {
        household::check_room(&mut tx, party_id, room.as_deref()).await?;
        sqlx::query!("UPDATE quests SET room_id = ? WHERE id = ?", room, quest_id)
            .execute(&mut *tx)
            .await?;
    }
    if let Some(blocker) = &req.blocked_by {
        household::check_blocker(&mut tx, party_id, &quest_id, blocker.as_deref()).await?;
        sqlx::query!(
            "UPDATE quests SET blocked_by = ? WHERE id = ?",
            blocker,
            quest_id
        )
        .execute(&mut *tx)
        .await?;
    }
    if let Some(window) = window {
        let (start, end, days) =
            window.map_or((None, None, None), |(s, e, d)| (Some(s), Some(e), Some(d)));
        sqlx::query!(
            "UPDATE quests SET window_start = ?, window_end = ?, window_days = ? WHERE id = ?",
            start,
            end,
            days,
            quest_id
        )
        .execute(&mut *tx)
        .await?;
    }
    if let Some(steps) = &steps {
        household::set_steps(&mut tx, &quest_id, steps).await?;
    }
    let old_text = (
        q.title.clone(),
        q.description.clone(),
        q.style_preset.clone(),
    );
    let style_preset = match req.style_preset {
        Some(preset) => {
            check_style_preset(&state, &mut tx, &user.id, preset.as_deref()).await?;
            preset
        }
        None => q.style_preset,
    };

    let title = req
        .title
        .as_deref()
        .map(validate_title)
        .transpose()?
        .unwrap_or(q.title);
    let description = match req.description {
        Some(d) => validate_description(d.as_deref())?,
        None => q.description,
    };
    let (difficulty, xp_reward) = match req.difficulty.as_deref() {
        Some(d) => {
            let d = parse_difficulty(d)?;
            (d.as_str().to_owned(), d.clamp_xp(q.xp_reward))
        }
        None => (q.difficulty, q.xp_reward),
    };
    let old_assignee = q.assignee_id.clone();
    let assignee_id = match req.assignee_id {
        Some(Some(a)) if !crate::party::is_member(&mut tx, party_id, &a).await? => {
            return Err(AppError::invalid("assignee_id", "not_a_member"));
        }
        Some(a) => a,
        None => q.assignee_id,
    };
    // A claim by someone other than the new assignee no longer makes sense.
    let accepted_by = q
        .accepted_by
        .filter(|a| assignee_id.as_ref().is_none_or(|x| x == a));
    let due_date = req.due_date.unwrap_or(q.due_date);
    let due_time = if due_date.is_none() {
        None
    } else {
        req.due_time.unwrap_or(q.due_time)
    };
    validate_due(due_date.as_deref(), due_time.as_deref())?;
    // A series is anchored at its current due date: moving the date moves the series.
    let rule = match &req.recurrence {
        Some(Some(r)) => Some(parse_recurrence(r, due_date.as_deref())?),
        Some(None) => None,
        None if q.series_id.is_some() && due_date.is_none() => {
            return Err(AppError::invalid("due_date", "required_by_recurrence"));
        }
        None => None,
    };
    let due_date = match (&rule, due_date) {
        (Some(rule), Some(date)) => Some(first_occurrence(rule, &date)),
        (_, date) => date,
    };
    let tz = party_time_zone(&mut tx, party_id).await?;
    let due_at = due_date
        .as_deref()
        .and_then(|d| time::due_at(d, due_time.as_deref(), &tz));
    let now = time::now_str();
    // A new title, description or style gets a new story.
    let retell = (&title, &description, &style_preset) != (&old_text.0, &old_text.1, &old_text.2);
    sqlx::query!(
        "UPDATE quests SET title = ?, description = ?, difficulty = ?, xp_reward = ?, assignee_id = ?, accepted_by = ?,
                           due_date = ?, due_time = ?, due_at = ?, updated_at = ?, style_preset = ?,
                           story_status = CASE WHEN ? THEN 'pending' ELSE story_status END,
                           story_rev = story_rev + ?
         WHERE id = ?",
        title,
        description,
        difficulty,
        xp_reward,
        assignee_id,
        accepted_by,
        due_date,
        due_time,
        due_at,
        now,
        style_preset,
        retell,
        retell,
        quest_id
    )
    .execute(&mut *tx)
    .await?;
    match (&rule, &q.series_id, &due_date) {
        (Some(rule), Some(id), Some(start)) => {
            let rrule = rule.to_rrule();
            sqlx::query!(
                "UPDATE quest_series SET rrule = ?, dtstart = ? WHERE id = ?",
                rrule,
                start,
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        (Some(rule), None, Some(start)) => {
            let id = series::create(&mut tx, party_id, rule, start).await?;
            sqlx::query!("UPDATE quests SET series_id = ? WHERE id = ?", id, quest_id)
                .execute(&mut *tx)
                .await?;
        }
        (None, Some(id), _) if matches!(req.recurrence, Some(None)) => {
            sqlx::query!("UPDATE quest_series SET active = 0 WHERE id = ?", id)
                .execute(&mut *tx)
                .await?;
        }
        (None, Some(id), Some(start)) => {
            sqlx::query!(
                "UPDATE quest_series SET dtstart = ? WHERE id = ?",
                start,
                id
            )
            .execute(&mut *tx)
            .await?;
        }
        _ => {}
    }
    let quest = load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    if assignee_id != old_assignee {
        notify_assigned(
            &state,
            party_id,
            &user.id,
            assignee_id.as_deref(),
            &quest_id,
        )
        .await?;
    }
    if retell {
        crate::story::spawn(&state, quest_id);
    }
    Ok(axum::Json(quest))
}

async fn delete_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let q = open_quest(&mut tx, party_id, &quest_id).await?;
    // Deleting the current occurrence ends the series (it would have no open quest).
    if let Some(id) = &q.series_id {
        sqlx::query!("UPDATE quest_series SET active = 0 WHERE id = ?", id)
            .execute(&mut *tx)
            .await?;
    }
    crate::rewards::refund_bounties(&mut tx, &quest_id).await?;
    sqlx::query!("DELETE FROM quests WHERE id = ?", quest_id)
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn accept_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let q = open_quest(&mut tx, party_id, &quest_id).await?;
    if q.assignee_id.as_ref().is_some_and(|a| *a != user.id) {
        return Err(AppError::forbidden_because("not_assignee"));
    }
    let now = time::now_str();
    sqlx::query!(
        "UPDATE quests SET accepted_by = ?, updated_at = ? WHERE id = ?",
        user.id,
        now,
        quest_id
    )
    .execute(&mut *tx)
    .await?;
    let quest = load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

async fn unaccept_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let q = open_quest(&mut tx, party_id, &quest_id).await?;
    if q.accepted_by.as_deref() == Some(user.id.as_str()) {
        let now = time::now_str();
        sqlx::query!(
            "UPDATE quests SET accepted_by = NULL, updated_at = ? WHERE id = ?",
            now,
            quest_id
        )
        .execute(&mut *tx)
        .await?;
    }
    let quest = load_quest(&mut tx, party_id, &quest_id).await?;
    tx.commit().await?;
    Ok(axum::Json(quest))
}

#[derive(Deserialize, Default)]
struct CompleteRequest {
    #[serde(default)]
    helper_ids: Vec<String>,
}

async fn complete_quest(
    State(state): State<AppState>,
    user: AuthUser,
    Path(quest_id): Path<String>,
    OptionalJson(body): OptionalJson<CompleteRequest>,
) -> AppResult<Response> {
    let party_id = user.party()?;
    let mut helpers = body.helper_ids;
    helpers.sort();
    helpers.dedup();
    if helpers.len() > 20 {
        return Err(AppError::invalid("helper_ids", "too_many"));
    }
    if helpers.contains(&user.id) {
        return Err(AppError::invalid("helper_ids", "contains_self"));
    }

    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let q = sqlx::query!(
        "SELECT q.status, q.assignee_id, q.xp_reward, q.title, q.story_title, q.difficulty, q.cursed_at,
                q.created_by, c.completed_by AS \"completed_by?\"
         FROM quests q LEFT JOIN quest_completions c ON c.quest_id = q.id
         WHERE q.id = ? AND q.party_id = ?",
        quest_id,
        party_id
    )
    .fetch_optional(&mut *tx)
    .await?
    .ok_or_else(AppError::not_found)?;
    if q.status == "completed" {
        // Idempotent for the completer (offline retries); a conflict for everyone else.
        if q.completed_by.as_deref() == Some(user.id.as_str()) {
            let completion = completion_json(&mut tx, &quest_id).await?;
            return Ok((StatusCode::OK, axum::Json(completion)).into_response());
        }
        return Err(AppError::conflict("quest_already_completed"));
    }
    if q.assignee_id.as_ref().is_some_and(|a| *a != user.id) {
        return Err(AppError::forbidden_because("not_assignee"));
    }
    for helper in &helpers {
        if !crate::party::is_member(&mut tx, party_id, helper).await? {
            return Err(AppError::invalid("helper_ids", "not_a_member"));
        }
    }
    household::check_completable(&mut tx, &quest_id).await?;

    let now = time::now_str();
    let next = record_completion(&mut tx, &quest_id, &user.id, &now).await?;
    let done = Completed {
        party_id,
        quest_id: &quest_id,
        user_id: &user.id,
        title: &q.title,
        story_title: q.story_title.as_deref(),
        // A curse left over from before the party turned curses off pays no bonus.
        cursed: q.cursed_at.is_some() && user.features.on(Feature::Curses),
        features: user.features,
        created_by: q.created_by.as_deref(),
        difficulty: Difficulty::parse(&q.difficulty).unwrap_or(Difficulty::Medium),
        streak: next.as_ref().map(|(streak, _)| *streak),
        now: &now,
    };
    let awarded = give_awards(&mut tx, &done, q.xp_reward, &helpers).await?;
    let effects = party_effects(&state, &mut tx, &done, &awarded).await?;
    let mut completion = completion_json(&mut tx, &quest_id)
        .await?
        .unwrap_or_default();
    if !awarded.boost.sources.is_empty() {
        completion["bonuses"] = json!(awarded.boost.sources);
    }
    // The stored awards keep only XP; the completer's gold was computed apart.
    for award in completion["awards"].as_array_mut().into_iter().flatten() {
        if award["user_id"] == user.id.as_str() && award["reason"] == "completed" {
            award["gold"] = json!(awarded.completer_gold);
        }
    }
    tx.commit().await?;
    notify_completion(&state, &done, &awarded.leveled, effects.defeated).await?;
    if let Some((_, Some(pending))) = next {
        crate::story::spawn(&state, pending);
    }
    for chapter in effects.chapters {
        crate::adventure::spawn_chapter(&state, party_id, chapter);
    }
    Ok((StatusCode::CREATED, axum::Json(completion)).into_response())
}

/// A quest being completed, as the steps after validation see it.
struct Completed<'a> {
    party_id: &'a str,
    quest_id: &'a str,
    user_id: &'a str,
    title: &'a str,
    story_title: Option<&'a str>,
    cursed: bool,
    /// The party's systems that are on.
    features: Features,
    /// `None` once the creator deleted their account.
    created_by: Option<&'a str>,
    difficulty: Difficulty,
    streak: Option<i64>,
    now: &'a str,
}

/// What the awards of a completion gave out.
struct Awarded {
    /// XP of every share together.
    total: i64,
    completer_gold: i64,
    boost: crate::perks::Boost,
    /// Members who reached a new level.
    leveled: Vec<String>,
}

/// What the completion did to the party: a defeated boss and campaign chapters to write.
struct PartyEffects {
    defeated: Option<String>,
    chapters: Vec<i64>,
}

/// Marks the quest completed and schedules the next one of its series.
async fn record_completion(
    tx: &mut Transaction<'_, Sqlite>,
    quest_id: &str,
    user_id: &str,
    now: &str,
) -> AppResult<Option<(i64, Option<String>)>> {
    sqlx::query!(
        "INSERT INTO quest_completions (quest_id, completed_by, completed_at) VALUES (?, ?, ?)",
        quest_id,
        user_id,
        now
    )
    .execute(&mut **tx)
    .await?;
    sqlx::query!(
        "UPDATE quests SET status = 'completed', updated_at = ? WHERE id = ?",
        now,
        quest_id
    )
    .execute(&mut **tx)
    .await?;
    series::on_completed(tx, quest_id).await
}

/// XP and gold for the completer and helpers, the bounty, and the feed entry.
async fn give_awards(
    tx: &mut SqliteConnection,
    done: &Completed<'_>,
    xp_reward: i64,
    helpers: &[String],
) -> AppResult<Awarded> {
    let (party_id, quest_id, user_id) = (done.party_id, done.quest_id, done.user_id);
    let base = game::award_xp(xp_reward, done.cursed);
    let mut shares = household::shares(tx, quest_id, user_id, helpers, base).await?;
    // Letting your own quest rot pays no curse bonus (audit B4).
    if done.cursed {
        let (plain, cursed) = (game::award_xp(xp_reward, false), base);
        for (recipient, _, xp) in shares.iter_mut() {
            if Some(recipient.as_str()) == done.created_by {
                *xp = (*xp * plain / cursed).max(1);
            }
        }
    }
    let boost =
        crate::perks::completion_boost(tx, party_id, user_id, done.features, time::now()).await?;
    // Gold comes from the award before the XP bonus, so the two bonuses do not multiply (audit B1).
    let mut completer_gold = boost.gold(shares[0].2);
    shares[0].2 = boost.xp(shares[0].2);
    // Daily soft cap (audit B3): beyond the day's full-rate XP, a member gets a quarter; gold alike.
    let tz = crate::party::time_zone(tx, party_id).await?;
    let day = time::local_day(done.now, &tz).ok_or_else(AppError::internal)?;
    let (from, to) = time::day_bounds(day, &tz).ok_or_else(AppError::internal)?;
    for (recipient, _, xp) in shares.iter_mut() {
        let earned = sqlx::query_scalar!(
            r#"SELECT COALESCE(SUM(amount), 0) AS "n!: i64" FROM xp_awards
               WHERE user_id = ? AND quest_id IS NOT NULL AND created_at >= ? AND created_at < ?"#,
            *recipient,
            from,
            to
        )
        .fetch_one(&mut *tx)
        .await?;
        let capped = game::soft_cap(earned, *xp);
        if recipient.as_str() == user_id && *xp > 0 {
            completer_gold = completer_gold * capped / *xp;
        }
        *xp = capped;
    }
    let gold = done.features.on(Feature::Gold);
    if !gold {
        completer_gold = 0;
    }
    let helper_ids: Vec<&str> = shares[1..].iter().map(|(id, ..)| id.as_str()).collect();
    let bounty = crate::rewards::bounty_of(tx, quest_id).await?;
    let data = json!({ "title": done.title, "story_title": done.story_title, "xp": shares[0].2,
                       "helper_ids": helper_ids, "streak": done.streak, "cursed": done.cursed,
                       "bounty": if gold { bounty } else { 0 } });
    activity::add(
        tx,
        party_id,
        Some(user_id),
        "quest_completed",
        Some(quest_id),
        data,
    )
    .await?;
    if bounty > 0 && gold {
        crate::rewards::earn(tx, user_id, bounty).await?;
    } else if bounty > 0 {
        // Without gold nobody wins the stakes; their owners get them back.
        crate::rewards::refund_bounties(tx, quest_id).await?;
    }
    let party_xp_before = sqlx::query_scalar!("SELECT xp FROM parties WHERE id = ?", party_id)
        .fetch_one(&mut *tx)
        .await?;
    let mut leveled = Vec::new();
    for (recipient, reason, amount) in &shares {
        let (recipient, reason, amount) = (recipient.as_str(), *reason, *amount);
        let gold = if recipient == user_id {
            completer_gold
        } else {
            amount
        };
        let award = Award {
            user_id: recipient,
            quest_id: Some(quest_id),
            reason,
            xp: amount,
            gold,
        };
        if award::give(tx, party_id, award, done.now).await? {
            leveled.push(recipient.to_owned());
        }
    }
    let total: i64 = shares.iter().map(|(.., xp)| xp).sum();
    let party_level = (
        game::party_level(party_xp_before),
        game::party_level(party_xp_before + total),
    );
    if party_level.1 > party_level.0 {
        let data =
            json!({ "level": party_level.1, "title_key": game::party_title_key(party_level.1) });
        activity::add(tx, party_id, Some(user_id), "party_level_up", None, data).await?;
    }
    Ok(Awarded {
        total,
        completer_gold,
        boost,
        leveled,
    })
}

/// Boss damage, seasons, campaign and orders, and the item drop.
async fn party_effects(
    state: &AppState,
    tx: &mut SqliteConnection,
    done: &Completed<'_>,
    awarded: &Awarded,
) -> AppResult<PartyEffects> {
    let (party_id, total, boost) = (done.party_id, awarded.total, &awarded.boost);
    let on = done.features;
    let defeated = if on.on(Feature::Boss) {
        let hit = total + total * boost.boss_pct / 100;
        crate::play::damage(tx, party_id, done.user_id, hit, on.on(Feature::Gold)).await?
    } else {
        None
    };
    let chapters = if on.on(Feature::Adventure) {
        crate::adventure::after_completion(tx, party_id, total, state.ai.enabled()).await?
    } else {
        vec![]
    };
    if state.item_drops && on.on(Feature::Drops) {
        crate::items::roll_drop(
            tx,
            party_id,
            done.user_id,
            done.difficulty,
            done.cursed,
            boost.drop,
        )
        .await?;
    }
    Ok(PartyEffects { defeated, chapters })
}

/// Pushes for a committed completion: a defeated boss, level-ups, and the completion itself.
async fn notify_completion(
    state: &AppState,
    done: &Completed<'_>,
    leveled: &[String],
    defeated: Option<String>,
) -> AppResult<()> {
    let (party_id, user_id) = (done.party_id, done.user_id);
    if let Some(activity) = defeated {
        let everyone = push::members_except(state, party_id, "").await?;
        push::notify(
            state,
            everyone,
            push::Kind::Party,
            ("activity_id", activity),
        );
    }
    let others = push::members_except(state, party_id, user_id).await?;
    if !leveled.is_empty() {
        // The completer saw their own level-up in the app, but not a helper's.
        let mut to = others.clone();
        if leveled.iter().any(|l| l != user_id) {
            to.push(user_id.to_owned());
        }
        push::notify(
            state,
            to,
            push::Kind::LevelUp,
            ("quest_id", done.quest_id.to_owned()),
        );
    }
    push::notify(
        state,
        others,
        push::Kind::QuestCompleted,
        ("quest_id", done.quest_id.to_owned()),
    );
    Ok(())
}

/// "New quest for you": to the assignee, or to everyone but the actor for quests for everyone.
async fn notify_assigned(
    state: &AppState,
    party_id: &str,
    actor: &str,
    assignee: Option<&str>,
    quest_id: &str,
) -> AppResult<()> {
    let users = match assignee {
        Some(a) if a == actor => return Ok(()),
        Some(a) => vec![a.to_owned()],
        None => push::members_except(state, party_id, actor).await?,
    };
    push::notify(
        state,
        users,
        push::Kind::QuestAssigned,
        ("quest_id", quest_id.to_owned()),
    );
    Ok(())
}

#[derive(Deserialize)]
struct FeedQuery {
    limit: Option<i64>,
    cursor: Option<String>,
}

async fn get_feed(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<FeedQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let limit = check_limit(q.limit)?;
    let fetch = limit + 1;
    let before = q.cursor.unwrap_or_else(|| "~".into());
    let rows = sqlx::query!(
        "SELECT id, type AS kind, actor_id, quest_id, data, created_at FROM activities
         WHERE party_id = ? AND id < ? ORDER BY id DESC LIMIT ?",
        party_id,
        before,
        fetch
    )
    .fetch_all(&state.db)
    .await?;
    let (rows, next_cursor) = page(rows, limit, |r| r.id.clone());
    let mut items: Vec<Value> = rows
        .into_iter()
        .map(|r| {
            json!({
                "id": r.id,
                "type": r.kind,
                "actor_id": r.actor_id,
                "quest_id": r.quest_id,
                "data": serde_json::from_str::<Value>(&r.data).unwrap_or_else(|_| json!({})),
                "created_at": r.created_at,
            })
        })
        .collect();
    let mut conn = state.db.acquire().await?;
    crate::social::with_reactions(&mut conn, &mut items).await?;
    Ok(axum::Json(
        json!({ "items": items, "next_cursor": next_cursor }),
    ))
}
