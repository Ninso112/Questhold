// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Party play (ADR 0013): the weekly boss, streak shields, cursed quests and quest swaps.

use axum::{
    extract::{Path, State},
    http::StatusCode,
    response::IntoResponse,
};
use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    ai::Prompt,
    auth::{self, AuthUser},
    error::{AppError, AppResult, Json},
    game, hero, i18n, me, new_id, push,
    rewards::{earn, spend},
    story, time,
};

const PROMPT: &str = include_str!("../prompts/boss.v1.md");
const TEMPLATE_BOSSES: usize = 6;

/// ISO week of a date, e.g. `2026-W50`.
pub fn iso_week(date: Date) -> String {
    let w = date.iso_week_date();
    format!("{}-W{:02}", w.year(), w.week())
}

pub async fn party_tz(db: &mut SqliteConnection, party_id: &str) -> AppResult<TimeZone> {
    let name = sqlx::query_scalar!("SELECT time_zone FROM parties WHERE id = ?", party_id)
        .fetch_one(db)
        .await?;
    Ok(TimeZone::get(&name).unwrap_or(TimeZone::UTC))
}

// ---------- boss ----------

/// Template texts for a boss, per language spoken in the party.
fn template_texts(locales: &[String], seed: &str) -> Value {
    let n = seed
        .bytes()
        .fold(0usize, |h, b| h.wrapping_mul(31).wrapping_add(b.into()))
        % TEMPLATE_BOSSES
        + 1;
    let mut texts = serde_json::Map::new();
    for locale in locales {
        texts.insert(
            locale.clone(),
            json!({
                "name": i18n::message(locale, &format!("boss-{n}-name")),
                "description": i18n::message(locale, &format!("boss-{n}-description")),
                "defeat": i18n::message(locale, &format!("boss-{n}-defeat")),
            }),
        );
    }
    Value::Object(texts)
}

pub async fn party_locales(db: &mut SqliteConnection, party_id: &str) -> AppResult<Vec<String>> {
    Ok(sqlx::query_scalar!(
        "SELECT DISTINCT locale FROM users WHERE party_id = ? ORDER BY locale",
        party_id
    )
    .fetch_all(db)
    .await?)
}

/// Creates this week's boss if the party has none yet; returns its week.
async fn ensure_boss(db: &mut SqliteConnection, party_id: &str, ai: bool) -> AppResult<String> {
    let tz = party_tz(db, party_id).await?;
    let today = time::now().to_zoned_datetime(tz).date();
    let week = iso_week(today);
    let exists = sqlx::query_scalar!(
        "SELECT hp FROM bosses WHERE party_id = ? AND week = ?",
        party_id,
        week
    )
    .fetch_optional(&mut *db)
    .await?
    .is_some();
    if exists {
        return Ok(week);
    }
    let members = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM users WHERE party_id = ?"#,
        party_id
    )
    .fetch_one(&mut *db)
    .await?;
    let since = time::fmt(time::now() - jiff::SignedDuration::from_hours(24 * 28));
    let recent = sqlx::query_scalar!(
        r#"SELECT COALESCE(SUM(a.amount), 0) AS "xp!: i64" FROM xp_awards a JOIN quests q ON q.id = a.quest_id
           WHERE q.party_id = ? AND a.created_at >= ?"#,
        party_id,
        since
    )
    .fetch_one(&mut *db)
    .await?;
    let hp = game::boss_hp(members, recent);
    let locales = party_locales(db, party_id).await?;
    let texts = template_texts(&locales, &format!("{party_id}{week}")).to_string();
    let status = if ai { "pending" } else { "ready" };
    let now = time::now_str();
    sqlx::query!(
        "INSERT OR IGNORE INTO bosses (party_id, week, hp, texts, status, created_at) VALUES (?, ?, ?, ?, ?, ?)",
        party_id,
        week,
        hp,
        texts,
        status,
        now
    )
    .execute(&mut *db)
    .await?;
    Ok(week)
}

/// Deals `amount` damage to this week's boss; returns the `boss_defeated` activity if it fell.
pub async fn damage(
    tx: &mut SqliteConnection,
    party_id: &str,
    actor: &str,
    amount: i64,
) -> AppResult<Option<String>> {
    let week = ensure_boss(tx, party_id, false).await?;
    let Some(b) = sqlx::query!(
        "UPDATE bosses SET damage = damage + ? WHERE party_id = ? AND week = ? AND defeated_at IS NULL
         RETURNING hp, damage, texts",
        amount,
        party_id,
        week
    )
    .fetch_optional(&mut *tx)
    .await?
    else {
        return Ok(None);
    };
    if b.damage < b.hp {
        return Ok(None);
    }
    let members = sqlx::query_scalar!("SELECT id FROM users WHERE party_id = ?", party_id)
        .fetch_all(&mut *tx)
        .await?;
    let reward = game::boss_reward(b.hp, members.len() as i64);
    let now = time::now_str();
    sqlx::query!(
        "UPDATE bosses SET defeated_at = ?, reward = ? WHERE party_id = ? AND week = ?",
        now,
        reward,
        party_id,
        week
    )
    .execute(&mut *tx)
    .await?;
    for member in &members {
        earn(tx, member, reward).await?;
    }
    let texts: Value = serde_json::from_str(&b.texts).unwrap_or_default();
    let names: serde_json::Map<String, Value> = texts
        .as_object()
        .into_iter()
        .flatten()
        .map(|(locale, t)| (locale.clone(), t["name"].clone()))
        .collect();
    let activity = auth::add_activity(
        tx,
        party_id,
        actor,
        "boss_defeated",
        None,
        json!({ "week": week, "reward": reward, "names": names }),
    )
    .await?;
    Ok(Some(activity))
}

pub fn texts_for(texts: &Value, locale: &str) -> Value {
    texts
        .get(locale)
        .or_else(|| texts.get("en"))
        .or_else(|| texts.as_object().and_then(|t| t.values().next()))
        .cloned()
        .unwrap_or(Value::Null)
}

/// `GET /party/boss`: this week's boss and how last week's fight ended.
pub async fn boss(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    let week = ensure_boss(&mut conn, party_id, state.ai.enabled()).await?;
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *conn)
        .await?;
    let b = sqlx::query!(
        "SELECT hp, damage, texts, status, reward, defeated_at FROM bosses WHERE party_id = ? AND week = ?",
        party_id,
        week
    )
    .fetch_one(&mut *conn)
    .await?;
    if b.status == "pending" {
        spawn_texts(&state, party_id, &week);
    }
    let previous = sqlx::query!(
        "SELECT week, texts, defeated_at FROM bosses WHERE party_id = ? AND week < ? ORDER BY week DESC LIMIT 1",
        party_id,
        week
    )
    .fetch_optional(&mut *conn)
    .await?
    .map(|p| {
        let texts: Value = serde_json::from_str(&p.texts).unwrap_or_default();
        json!({ "week": p.week, "name": texts_for(&texts, &locale)["name"], "defeated": p.defeated_at.is_some() })
    });
    let texts: Value = serde_json::from_str(&b.texts).unwrap_or_default();
    let t = texts_for(&texts, &locale);
    Ok(axum::Json(json!({
        "week": week,
        "name": t["name"],
        "description": t["description"],
        "defeat_text": t["defeat"],
        "texts_pending": b.status == "pending",
        "hp": b.hp,
        "damage": b.damage.min(b.hp),
        "defeated_at": b.defeated_at,
        "reward": b.reward,
        "previous": previous,
    })))
}

fn spawn_texts(state: &AppState, party_id: &str, week: &str) {
    let key = format!("boss:{party_id}:{week}");
    if !state.start(&key) {
        return;
    }
    let (state, party_id, week) = (state.clone(), party_id.to_owned(), week.to_owned());
    tokio::spawn(async move {
        if let Err(e) = write_texts(&state, &party_id, &week).await {
            tracing::error!(party_id, error = ?e, "writing the boss failed");
        }
        state.done(&key);
    });
}

async fn write_texts(state: &AppState, party_id: &str, week: &str) -> AppResult<()> {
    let mut conn = state.db.acquire().await?;
    let chores = sqlx::query_scalar!(
        "SELECT title FROM quests WHERE party_id = ? AND status = 'open' ORDER BY created_at LIMIT 10",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let stored = sqlx::query_scalar!(
        "SELECT texts FROM bosses WHERE party_id = ? AND week = ?",
        party_id,
        week
    )
    .fetch_one(&mut *conn)
    .await?;
    let mut texts: Value = serde_json::from_str(&stored).unwrap_or_default();
    let style = crate::style::party_style(state, party_id).await?.style;
    for locale in party_locales(&mut conn, party_id).await? {
        if !story::reserve(state, party_id).await? {
            break;
        }
        let prompt = Prompt {
            system: PROMPT
                .replace("{language}", &locale)
                .replace("{style}", &state.styles.instructions(&style)),
            user: format!(
                "Invent this week's boss.\n\n<boss_data>\n{}\n</boss_data>",
                story::as_data(&json!({ "open_chores": chores }))
            ),
            schema: json!({
                "type": "object",
                "properties": {
                    "name": { "type": "string" },
                    "description": { "type": "string" },
                    "defeat": { "type": "string" },
                },
                "required": ["name", "description", "defeat"],
                "additionalProperties": false,
            }),
        };
        match state.ai.generate(&prompt, validate_boss).await {
            Ok(t) => texts[locale] = t,
            Err(e) => tracing::warn!(error = %e, "boss generation failed; keeping the template"),
        }
    }
    let texts = texts.to_string();
    sqlx::query!(
        "UPDATE bosses SET texts = ?, status = 'ready' WHERE party_id = ? AND week = ?",
        texts,
        party_id,
        week
    )
    .execute(&mut *conn)
    .await?;
    Ok(())
}

fn validate_boss(v: &Value) -> Result<Value, String> {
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
    let name = field("name", 50)?;
    if name.contains('\n') {
        return Err("`name` must be a single line".into());
    }
    Ok(
        json!({ "name": name, "description": field("description", 320)?, "defeat": field("defeat", 260)? }),
    )
}

// ---------- streak shields ----------

/// Whether the member has not used their free shield in `week` yet.
async fn free_shield_unused(
    db: &mut SqliteConnection,
    user_id: &str,
    week: &str,
) -> AppResult<bool> {
    let days = sqlx::query_scalar!(
        "SELECT day FROM shield_uses WHERE user_id = ? AND kind = 'free'",
        user_id
    )
    .fetch_all(db)
    .await?;
    Ok(!days
        .iter()
        .filter_map(|d| d.parse::<Date>().ok())
        .any(|d| iso_week(d) == week))
}

/// For `/me`: the free shield of the current week is still there.
pub async fn free_shield_available(
    db: &mut SqliteConnection,
    user_id: &str,
    tz_name: &str,
) -> AppResult<bool> {
    let tz = TimeZone::get(tz_name).unwrap_or(TimeZone::UTC);
    let week = iso_week(time::now().to_zoned_datetime(tz).date());
    free_shield_unused(db, user_id, &week).await
}

/// `POST /me/shields`: buys a streak shield.
pub async fn buy_shield(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let held = sqlx::query_scalar!("SELECT shields FROM users WHERE id = ?", user.id)
        .fetch_one(&mut *tx)
        .await?;
    if held >= game::MAX_SHIELDS {
        return Err(AppError::conflict("too_many_shields"));
    }
    let cost = crate::perks::price(&mut tx, &user, game::SHIELD_PRICE).await?;
    spend(&mut tx, &user.id, cost).await?;
    sqlx::query!(
        "UPDATE users SET shields = shields + 1 WHERE id = ?",
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// After each party-local midnight: covers yesterday with a shield for every member whose day
/// streak would otherwise break. Runs once per party and day (`parties.streak_day`).
pub async fn guard_streaks(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let parties = sqlx::query!("SELECT id, time_zone, streak_day FROM parties")
        .fetch_all(&state.db)
        .await?;
    let mut used = 0;
    for p in parties {
        let tz = TimeZone::get(&p.time_zone).unwrap_or(TimeZone::UTC);
        let today = now.to_zoned_datetime(tz.clone()).date();
        let (Ok(yesterday), Ok(before)) = (
            today.yesterday(),
            today.yesterday().and_then(|d| d.yesterday()),
        ) else {
            continue;
        };
        let day = yesterday.to_string();
        if p.streak_day.as_deref() >= Some(day.as_str()) {
            continue;
        }
        let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
        let members = sqlx::query!("SELECT id, xp, shields FROM users WHERE party_id = ?", p.id)
            .fetch_all(&mut *tx)
            .await?;
        for m in members {
            let deeds = hero::deeds_of(&mut tx, &m.id, &p.id).await?;
            let days = hero::streak_days(&mut tx, &m.id, &deeds, &tz).await?;
            if days.contains(&yesterday) || !days.contains(&before) {
                continue;
            }
            let kind = if game::level_for_xp(m.xp) >= game::FREE_SHIELD_LEVEL
                && free_shield_unused(&mut tx, &m.id, &iso_week(yesterday)).await?
            {
                "free"
            } else if m.shields > 0 {
                sqlx::query!("UPDATE users SET shields = shields - 1 WHERE id = ?", m.id)
                    .execute(&mut *tx)
                    .await?;
                "bought"
            } else {
                continue;
            };
            sqlx::query!(
                "INSERT OR IGNORE INTO shield_uses (user_id, day, kind) VALUES (?, ?, ?)",
                m.id,
                day,
                kind
            )
            .execute(&mut *tx)
            .await?;
            used += 1;
        }
        sqlx::query!("UPDATE parties SET streak_day = ? WHERE id = ?", day, p.id)
            .execute(&mut *tx)
            .await?;
        tx.commit().await?;
    }
    Ok(used)
}

// ---------- cursed quests ----------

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
        // Rest days are dates in the party's time zone.
        let today = crate::series::local_date(now, &p.time_zone).to_string();
        cursed.extend(sqlx::query!(
        "UPDATE quests SET cursed_at = ?, story_status = 'pending', story_rev = story_rev + 1
         WHERE party_id = ? AND status = 'open' AND accepted_by IS NULL AND cursed_at IS NULL
           -- A watchtower holds the curse off a day per level (ADR 0017).
           AND created_at <= strftime('%Y-%m-%dT%H:%M:%SZ', ?, '-' || (SELECT COALESCE(MAX(b.level), 0)
               FROM buildings b WHERE b.party_id = quests.party_id AND b.key = 'watchtower') || ' days')
           -- Nobody curses the chores of someone resting (ADR 0016).
           AND NOT EXISTS (SELECT 1 FROM rests r WHERE r.user_id = quests.assignee_id
                           AND r.from_date <= ? AND r.until_date >= ?)
         RETURNING id, party_id, title",
        at,
        p.id,
        cutoff,
        today,
        today
    )
    .fetch_all(&mut *tx)
    .await?);
    }
    for q in &cursed {
        let (id, data) = (new_id(), json!({ "title": q.title }).to_string());
        sqlx::query!(
            "INSERT INTO activities (id, party_id, actor_id, type, quest_id, data, created_at)
             VALUES (?, ?, NULL, 'quest_cursed', ?, ?, ?)",
            id,
            q.party_id,
            q.id,
            data,
            at
        )
        .execute(&mut *tx)
        .await?;
    }
    tx.commit().await?;
    for q in &cursed {
        story::spawn(state, q.id.clone());
    }
    Ok(cursed.len())
}

// ---------- swaps ----------

#[derive(Deserialize)]
pub struct SwapOffer {
    to_user_id: String,
    give_quest_id: String,
    take_quest_id: String,
}

/// Whether an open quest of the party is `user_id`'s: assigned to them, or claimed by them.
async fn belongs_to(
    db: &mut SqliteConnection,
    party_id: &str,
    quest_id: &str,
    user_id: &str,
) -> AppResult<bool> {
    Ok(sqlx::query_scalar!(
        "SELECT id FROM quests WHERE id = ?1 AND party_id = ?2 AND status = 'open'
           AND (assignee_id = ?3 OR (assignee_id IS NULL AND accepted_by = ?3))",
        quest_id,
        party_id,
        user_id
    )
    .fetch_optional(db)
    .await?
    .is_some())
}

async fn swap_json(db: &mut SqliteConnection, party_id: &str, id: &str) -> AppResult<Value> {
    let s = sqlx::query!(
        r#"SELECT s.id, s.from_user, s.to_user, s.give_quest_id, s.take_quest_id, s.status, s.created_at,
                  s.decided_at, g.title AS give_title, t.title AS take_title
           FROM swaps s JOIN quests g ON g.id = s.give_quest_id JOIN quests t ON t.id = s.take_quest_id
           WHERE s.id = ? AND s.party_id = ?"#,
        id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    Ok(json!({
        "id": s.id, "from_user_id": s.from_user, "to_user_id": s.to_user,
        "give": { "quest_id": s.give_quest_id, "title": s.give_title },
        "take": { "quest_id": s.take_quest_id, "title": s.take_title },
        "status": s.status, "created_at": s.created_at, "decided_at": s.decided_at,
    }))
}

/// `GET /party/swaps`: open offers to or from the caller.
pub async fn swaps(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut conn = state.db.acquire().await?;
    let ids = sqlx::query_scalar!(
        "SELECT id FROM swaps WHERE party_id = ?1 AND status = 'pending' AND (from_user = ?2 OR to_user = ?2)
         ORDER BY created_at DESC, id DESC",
        party_id,
        user.id
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut items = vec![];
    for id in ids {
        items.push(swap_json(&mut conn, party_id, &id).await?);
    }
    Ok(axum::Json(json!({ "items": items })))
}

pub async fn offer_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<SwapOffer>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    if req.to_user_id == user.id {
        return Err(AppError::invalid("to_user_id", "self"));
    }
    if req.give_quest_id == req.take_quest_id {
        return Err(AppError::invalid("take_quest_id", "same_quest"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if !belongs_to(&mut tx, party_id, &req.give_quest_id, &user.id).await? {
        return Err(AppError::invalid("give_quest_id", "not_yours"));
    }
    if !belongs_to(&mut tx, party_id, &req.take_quest_id, &req.to_user_id).await? {
        return Err(AppError::invalid("take_quest_id", "not_theirs"));
    }
    let id = new_id();
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO swaps (id, party_id, from_user, to_user, give_quest_id, take_quest_id, status, created_at)
         VALUES (?, ?, ?, ?, ?, ?, 'pending', ?)",
        id,
        party_id,
        user.id,
        req.to_user_id,
        req.give_quest_id,
        req.take_quest_id,
        now
    )
    .execute(&mut *tx)
    .await?;
    let swap = swap_json(&mut tx, party_id, &id).await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![req.to_user_id],
        push::Kind::Party,
        ("swap_id", id),
    );
    Ok((StatusCode::CREATED, axum::Json(swap)))
}

/// A pending swap of the party in which the caller has `role` (`from_user` or `to_user`).
async fn pending_swap(
    db: &mut SqliteConnection,
    party_id: &str,
    swap_id: &str,
    user_id: &str,
    offerer: bool,
) -> AppResult<(String, String, String, String)> {
    let s = sqlx::query!(
        "SELECT from_user, to_user, give_quest_id, take_quest_id, status FROM swaps WHERE id = ? AND party_id = ?",
        swap_id,
        party_id
    )
    .fetch_optional(db)
    .await?
    .ok_or_else(AppError::not_found)?;
    let mine = if offerer { &s.from_user } else { &s.to_user };
    if mine != user_id {
        return Err(AppError::forbidden());
    }
    if s.status != "pending" {
        return Err(AppError::conflict("swap_closed"));
    }
    Ok((s.from_user, s.to_user, s.give_quest_id, s.take_quest_id))
}

async fn close_swap(db: &mut SqliteConnection, swap_id: &str, status: &str) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE swaps SET status = ?, decided_at = ? WHERE id = ?",
        status,
        now,
        swap_id
    )
    .execute(db)
    .await?;
    Ok(())
}

/// Hands an open quest over from one member to another (assignment and claim).
async fn hand_over(
    db: &mut SqliteConnection,
    quest_id: &str,
    from: &str,
    to: &str,
) -> AppResult<()> {
    let now = time::now_str();
    sqlx::query!(
        "UPDATE quests SET assignee_id = CASE WHEN assignee_id = ?1 THEN ?2 ELSE assignee_id END,
                           accepted_by = ?2, updated_at = ?3
         WHERE id = ?4",
        from,
        to,
        now,
        quest_id
    )
    .execute(db)
    .await?;
    Ok(())
}

pub async fn accept_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let (from, to, give, take) = pending_swap(&mut tx, party_id, &swap_id, &user.id, false).await?;
    if !belongs_to(&mut tx, party_id, &give, &from).await?
        || !belongs_to(&mut tx, party_id, &take, &to).await?
    {
        close_swap(&mut tx, &swap_id, "withdrawn").await?;
        tx.commit().await?;
        return Err(AppError::conflict("swap_outdated"));
    }
    hand_over(&mut tx, &give, &from, &to).await?;
    hand_over(&mut tx, &take, &to, &from).await?;
    close_swap(&mut tx, &swap_id, "accepted").await?;
    let swap = swap_json(&mut tx, party_id, &swap_id).await?;
    let activity = auth::add_activity(
        &mut tx,
        party_id,
        &to,
        "quest_swapped",
        None,
        json!({ "with_user_id": from, "gave": swap["take"]["title"], "got": swap["give"]["title"] }),
    )
    .await?;
    tx.commit().await?;
    push::notify(
        &state,
        vec![from],
        push::Kind::Party,
        ("activity_id", activity),
    );
    Ok(axum::Json(swap))
}

pub async fn decline_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    pending_swap(&mut tx, party_id, &swap_id, &user.id, false).await?;
    close_swap(&mut tx, &swap_id, "declined").await?;
    let swap = swap_json(&mut tx, party_id, &swap_id).await?;
    tx.commit().await?;
    Ok(axum::Json(swap))
}

pub async fn withdraw_swap(
    State(state): State<AppState>,
    user: AuthUser,
    Path(swap_id): Path<String>,
) -> AppResult<StatusCode> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    pending_swap(&mut tx, party_id, &swap_id, &user.id, true).await?;
    close_swap(&mut tx, &swap_id, "withdrawn").await?;
    tx.commit().await?;
    Ok(StatusCode::NO_CONTENT)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_weeks() {
        assert_eq!(iso_week("2026-12-09".parse().unwrap()), "2026-W50");
        assert_eq!(iso_week("2027-01-01".parse().unwrap()), "2026-W53");
        assert_eq!(iso_week("2027-01-04".parse().unwrap()), "2027-W01");
    }
}
