// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The weekly boss: hit points from the party's recent XP, damage from completions, texts by the AI.

use axum::{extract::State, response::IntoResponse};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use super::iso_week;
use crate::{
    AppState, activity, ai::Prompt, auth::AuthUser, error::AppResult, features::Feature, game,
    i18n, rewards::earn, story, time,
};

const PROMPT: &str = include_str!("../../prompts/boss.v1.md");
const TEMPLATE_BOSSES: usize = 6;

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
    let tz = crate::party::time_zone(db, party_id).await?;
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
    let members = crate::party::member_count(&mut *db, party_id).await?;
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
/// Without `gold` the party plays without it, and the boss pays nothing.
pub async fn damage(
    tx: &mut SqliteConnection,
    party_id: &str,
    actor: &str,
    amount: i64,
    gold: bool,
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
    let reward = if gold {
        game::boss_reward(b.hp, members.len() as i64)
    } else {
        0
    };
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
    let activity = activity::add(
        tx,
        party_id,
        Some(actor),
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
    let party_id = user.party_with(Feature::Boss)?;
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
    let locales = party_locales(&mut conn, party_id).await?;
    if !locales.is_empty() && story::reserve(state, party_id).await? {
        let prompt = Prompt {
            system: PROMPT
                .replace("{language}", &story::languages(&locales))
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
        match story::generate_all(state, prompt, &locales, validate_boss).await {
            Ok(all) => all.into_iter().for_each(|(locale, t)| texts[locale] = t),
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
