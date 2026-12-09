// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The nightly chronicle: 1–2 sentences per party, local day and language about what the heroes
//! did today, in the party's narrative style. [`run_due`] is idempotent: a chronicle is written at
//! most once per party, day and language (primary key), also across restarts.

use axum::{Router, extract::State, response::IntoResponse, routing::get};
use jiff::{Timestamp, civil, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    AppState,
    ai::Prompt,
    auth::AuthUser,
    error::{AppError, AppResult, Query},
    features::Feature,
    i18n,
    paging::{check_limit, page},
    story::{self, Source},
    style::Style,
    time,
};

const PROMPT: &str = include_str!("../prompts/chronicle.v1.md");
const WEEKLY_PROMPT: &str = include_str!("../prompts/weekly.v1.md");

/// What happened on one day, ready for the prompt and the template.
pub struct Day {
    /// `{"heroes": [...]}` for `<day_data>`.
    pub data: Value,
    pub names: Vec<String>,
    pub quests: i64,
}

/// The heroes' achievements between two instants (the party's local day).
pub async fn day(state: &AppState, party_id: &str, from: &str, to: &str) -> AppResult<Day> {
    let awards = sqlx::query!(
        r#"SELECT a.user_id, u.display_name, a.reason, a.amount, a.level_before, a.level_after, q.id AS quest_id,
                  COALESCE(q.story_title, q.title) AS "title!: String", s.streak AS "streak?"
           FROM xp_awards a JOIN users u ON u.id = a.user_id JOIN quests q ON q.id = a.quest_id
           LEFT JOIN quest_series s ON s.id = q.series_id
           WHERE q.party_id = ? AND a.created_at >= ? AND a.created_at < ?
           ORDER BY a.created_at, a.id"#,
        party_id,
        from,
        to
    )
    .fetch_all(&state.db)
    .await?;
    let mut heroes: Vec<(String, String, Vec<Value>, Option<i64>)> = vec![];
    let mut quest_ids = std::collections::BTreeSet::new();
    for a in awards {
        quest_ids.insert(a.quest_id);
        let index = match heroes.iter().position(|h| h.0 == a.user_id) {
            Some(i) => i,
            None => {
                heroes.push((a.user_id.clone(), a.display_name.clone(), vec![], None));
                heroes.len() - 1
            }
        };
        let hero = &mut heroes[index];
        let mut quest = json!({ "title": a.title, "xp": a.amount });
        if a.reason == "helped" {
            quest["helped"] = json!(true);
        } else if let Some(streak) = a.streak.filter(|s| *s >= 2) {
            quest["streak"] = json!(streak);
        }
        hero.2.push(quest);
        if a.level_after > a.level_before {
            hero.3 = Some(a.level_after);
        }
    }
    let data = json!({
        "heroes": heroes.iter().map(|(_, name, quests, level)| {
            json!({ "name": name, "quests": quests, "level_reached": level })
        }).collect::<Vec<_>>(),
    });
    Ok(Day {
        data,
        names: heroes.into_iter().map(|h| h.1).collect(),
        quests: quest_ids.len() as i64,
    })
}

/// Writes the chronicle text for each of `locales`, in that order, in one AI request; never fails
/// because of the AI (template instead).
pub async fn write(
    state: &AppState,
    party_id: &str,
    style: &Style,
    locales: &[String],
    day: &Day,
) -> AppResult<Vec<(String, Source)>> {
    let fallback = |source: Source| {
        locales
            .iter()
            .map(|locale| {
                let text = if day.names.is_empty() {
                    i18n::message(locale, "chronicle-empty")
                } else {
                    i18n::message_with(
                        locale,
                        "chronicle-fallback",
                        &[
                            ("heroes", day.names.join(", ").into()),
                            ("count", day.quests.into()),
                        ],
                    )
                };
                (text, source)
            })
            .collect()
    };
    if !state.ai.enabled() {
        return Ok(fallback(Source::Fallback));
    }
    if !story::reserve(state, party_id).await? {
        return Ok(fallback(Source::LimitReached));
    }
    let prompt = prompt(state, style, &story::languages(locales), day);
    match story::generate_all(state, prompt, locales, validate).await {
        Ok(all) => Ok(all
            .into_iter()
            .map(|(_, text)| (text, Source::Ai))
            .collect()),
        Err(e) => {
            tracing::warn!(error = %e, "chronicle generation failed; using a template");
            Ok(fallback(Source::Fallback))
        }
    }
}

fn prompt(state: &AppState, style: &Style, locale: &str, day: &Day) -> Prompt {
    text_prompt(
        state,
        PROMPT,
        style,
        locale,
        "Write the chronicle of this day.",
        "day_data",
        &day.data,
    )
}

/// A prompt whose answer is `{"text": ...}`, with `data` in a `<tag>` block.
fn text_prompt(
    state: &AppState,
    system: &str,
    style: &Style,
    locale: &str,
    task: &str,
    tag: &str,
    data: &Value,
) -> Prompt {
    Prompt {
        system: system
            .replace("{language}", locale)
            .replace("{style}", &state.styles.instructions(style)),
        user: format!("{task}\n\n<{tag}>\n{}\n</{tag}>", story::as_data(data)),
        schema: json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"],
            "additionalProperties": false,
        }),
    }
}

fn validate(v: &Value) -> Result<String, String> {
    validate_len(v, 400)
}

fn validate_len(v: &Value, max: usize) -> Result<String, String> {
    let text = v["text"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("`text` must be a non-empty string")?;
    if text.chars().count() > max {
        return Err(format!("`text` is longer than {max} characters"));
    }
    Ok(text.to_owned())
}

/// Writes every chronicle that is due at `now` and not written yet; returns how many were written.
/// A day missed entirely (server down all evening) is not written afterwards.
pub async fn run_due(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let active_since =
        time::fmt(now - jiff::SignedDuration::from_hours(24 * crate::game::ACTIVE_DAYS));
    let parties = sqlx::query!(
        "SELECT id, time_zone, chronicle_time, chronicle_when_empty FROM parties p
         WHERE NOT EXISTS (SELECT 1 FROM party_features_off o WHERE o.party_id = p.id AND o.feature = 'chronicle')
           -- Someone opened the app in the last 30 days (tokens refresh every 15 minutes).
           AND EXISTS (SELECT 1 FROM refresh_tokens r JOIN users u ON u.id = r.user_id
                       WHERE u.party_id = p.id AND r.created_at >= ?)",
        active_since
    )
    .fetch_all(&state.db)
    .await?;
    let mut written = 0;
    for p in parties {
        match run_party(
            state,
            now,
            &p.id,
            &p.time_zone,
            &p.chronicle_time,
            &p.chronicle_when_empty,
        )
        .await
        {
            Ok(n) => written += n,
            Err(e) => tracing::error!(party_id = p.id, error = ?e, "nightly chronicle failed"),
        }
    }
    Ok(written)
}

async fn run_party(
    state: &AppState,
    now: Timestamp,
    party_id: &str,
    tz: &str,
    at: &str,
    when_empty: &str,
) -> AppResult<usize> {
    let tz = TimeZone::get(tz).unwrap_or(TimeZone::UTC);
    let local = now.to_zoned_datetime(tz.clone());
    let at: civil::Time = format!("{at}:00")
        .parse()
        .unwrap_or(civil::time(20, 0, 0, 0));
    if local.time() < at {
        return Ok(0);
    }
    let date = local.date();
    let today = date.to_string();
    let missing = sqlx::query_scalar!(
        "SELECT DISTINCT locale FROM users WHERE party_id = ?
         AND locale NOT IN (SELECT locale FROM chronicles WHERE party_id = ? AND day = ?)
         ORDER BY locale",
        party_id,
        party_id,
        today
    )
    .fetch_all(&state.db)
    .await?;
    if missing.is_empty() {
        return Ok(0);
    }
    let (from, to) = time::day_bounds(date, &tz).ok_or_else(AppError::internal)?;
    let day = day(state, party_id, &from, &to).await?;
    let style = crate::style::party_style(state, party_id).await?.style;
    if date.weekday() == jiff::civil::Weekday::Sunday {
        weekly(
            state,
            party_id,
            date,
            &tz,
            &style,
            &missing,
            when_empty == "skip",
        )
        .await?;
    }
    let texts = if day.names.is_empty() && when_empty == "skip" {
        None
    } else {
        Some(write(state, party_id, &style, &missing, &day).await?)
    };
    for (i, locale) in missing.iter().enumerate() {
        let (text, source) = match &texts {
            None => (None, "skipped"),
            Some(texts) => {
                let (text, source) = texts[i].clone();
                (
                    Some(text),
                    if source == Source::Ai {
                        "ai"
                    } else {
                        "fallback"
                    },
                )
            }
        };
        let created = time::now_str();
        let written = sqlx::query!(
            "INSERT OR IGNORE INTO chronicles (party_id, day, locale, text, source, created_at)
             VALUES (?, ?, ?, ?, ?, ?)",
            party_id,
            today,
            locale,
            text,
            source,
            created
        )
        .execute(&state.db)
        .await?
        .rows_affected()
            == 1;
        if written && text.is_some() {
            let readers = sqlx::query_scalar!(
                "SELECT id FROM users WHERE party_id = ? AND locale = ?",
                party_id,
                locale
            )
            .fetch_all(&state.db)
            .await?;
            crate::push::notify(
                state,
                readers,
                crate::push::Kind::Chronicle,
                ("day", today.clone()),
            );
        }
    }
    Ok(missing.len())
}

/// Writes the weekly review ending on `sunday` for `locales` (ADR 0013).
#[allow(clippy::too_many_arguments)]
async fn weekly(
    state: &AppState,
    party_id: &str,
    sunday: civil::Date,
    tz: &TimeZone,
    style: &Style,
    locales: &[String],
    skip_empty: bool,
) -> AppResult<()> {
    let monday = sunday
        .checked_sub(jiff::Span::new().days(6))
        .map_err(|_| AppError::internal())?;
    let (from, _) = time::day_bounds(monday, tz).ok_or_else(AppError::internal)?;
    let (_, to) = time::day_bounds(sunday, tz).ok_or_else(AppError::internal)?;
    let week = crate::play::iso_week(sunday);
    let heroes = sqlx::query!(
        r#"SELECT u.display_name, u.epithet, SUM(a.amount) AS "xp!: i64",
                  SUM(a.reason = 'completed') AS "completed!: i64", SUM(a.reason = 'helped') AS "helped!: i64"
           FROM xp_awards a JOIN users u ON u.id = a.user_id JOIN quests q ON q.id = a.quest_id
           WHERE q.party_id = ? AND a.created_at >= ? AND a.created_at < ?
           GROUP BY u.id ORDER BY 3 DESC, u.display_name"#,
        party_id,
        from,
        to
    )
    .fetch_all(&state.db)
    .await?;
    let waiting = sqlx::query!(
        "SELECT title, created_at FROM quests WHERE party_id = ? AND status = 'open' ORDER BY created_at LIMIT 1",
        party_id
    )
    .fetch_optional(&state.db)
    .await?;
    let boss = sqlx::query!(
        "SELECT texts, defeated_at FROM bosses WHERE party_id = ? AND week = ?",
        party_id,
        week
    )
    .fetch_optional(&state.db)
    .await?;
    if heroes.is_empty() && skip_empty {
        return Ok(());
    }
    let total_xp: i64 = heroes.iter().map(|h| h.xp).sum();
    let quests: i64 = heroes.iter().map(|h| h.completed).sum();
    let names: Vec<String> = heroes
        .iter()
        .map(|h| match &h.epithet {
            Some(e) => format!("{} {e}", h.display_name),
            None => h.display_name.clone(),
        })
        .collect();
    let top_helper = heroes
        .iter()
        .filter(|h| h.helped > 0)
        .max_by_key(|h| h.helped)
        .map(|h| h.display_name.clone());
    let data = json!({
        "heroes": heroes.iter().zip(&names).map(|(h, name)| json!({
            "name": name, "xp": h.xp, "completed": h.completed, "helped": h.helped,
        })).collect::<Vec<_>>(),
        "top_helper": top_helper,
        "longest_waiting": waiting.as_ref().map(|w| w.title.clone()),
        "boss": boss.as_ref().map(|b| json!({
            "names": serde_json::from_str::<Value>(&b.texts).unwrap_or_default(),
            "defeated": b.defeated_at.is_some(),
        })),
        "xp": total_xp,
        "quests": quests,
    });
    let written = if state.ai.enabled() && story::reserve(state, party_id).await? {
        let prompt = text_prompt(
            state,
            WEEKLY_PROMPT,
            style,
            &story::languages(locales),
            "Write the review of this week.",
            "week_data",
            &data,
        );
        match story::generate_all(state, prompt, locales, |v| validate_len(v, 600)).await {
            Ok(texts) => Some(texts),
            Err(e) => {
                tracing::warn!(error = %e, "weekly review failed; using a template");
                None
            }
        }
    } else {
        None
    };
    for (i, locale) in locales.iter().enumerate() {
        let fallback = if heroes.is_empty() {
            i18n::message(locale, "weekly-empty")
        } else {
            i18n::message_with(
                locale,
                "weekly-fallback",
                &[
                    ("xp", total_xp.into()),
                    ("count", quests.into()),
                    ("heroes", names.join(", ").into()),
                ],
            )
        };
        let (text, source) = match &written {
            Some(texts) => (texts[i].1.clone(), "ai"),
            None => (fallback, "fallback"),
        };
        let (day, now, stored) = (sunday.to_string(), time::now_str(), data.to_string());
        sqlx::query!(
            "INSERT OR IGNORE INTO weekly_reviews (party_id, week, locale, day, text, source, data, created_at)
             VALUES (?, ?, ?, ?, ?, ?, ?, ?)",
            party_id,
            week,
            locale,
            day,
            text,
            source,
            stored,
            now
        )
        .execute(&state.db)
        .await?;
    }
    Ok(())
}

pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(list))
}

#[derive(Deserialize)]
struct ListQuery {
    limit: Option<i64>,
    /// The `cursor` of the last item of the previous page.
    cursor: Option<String>,
}

/// `GET /party/chronicles`: daily chronicles and weekly reviews, newest first, in the user's
/// language where available. A weekly review comes before the chronicle of its Sunday.
async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Chronicle)?;
    let limit = check_limit(q.limit)?;
    let valid_cursor =
        |c: &str| c.len() == 11 && time::valid_date(&c[..10]) && matches!(&c[10..], "a" | "b");
    if q.cursor.as_deref().is_some_and(|c| !valid_cursor(c)) {
        return Err(AppError::invalid("cursor", "invalid"));
    }
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&state.db)
        .await?;
    let fetch = limit + 1;
    let rows = sqlx::query!(
        r#"SELECT key AS "key!: String", kind AS "kind!: String", week, day AS "day!: String",
                  locale AS "locale!: String", text AS "text!: String", source AS "source!: String",
                  data AS "data?: String", created_at AS "created_at!: String"
           FROM (SELECT day || 'a' AS key, 'day' AS kind, NULL AS week, day, locale, text, source, NULL AS data,
                        created_at,
                        ROW_NUMBER() OVER (
                            PARTITION BY day ORDER BY locale = ?1 DESC, locale = 'en' DESC, locale) AS rank
                 FROM chronicles WHERE party_id = ?2 AND source != 'skipped'
                 UNION ALL
                 SELECT day || 'b', 'week', week, day, locale, text, source, data, created_at,
                        ROW_NUMBER() OVER (
                            PARTITION BY week ORDER BY locale = ?1 DESC, locale = 'en' DESC, locale)
                 FROM weekly_reviews WHERE party_id = ?2)
           WHERE rank = 1 AND (?3 IS NULL OR key < ?3) ORDER BY key DESC LIMIT ?4"#,
        locale,
        party_id,
        q.cursor,
        fetch
    )
    .fetch_all(&state.db)
    .await?;
    let (rows, next) = page(rows, limit, |r| r.key.clone());
    let items: Vec<_> = rows
        .into_iter()
        .map(|r| {
            json!({
                "kind": r.kind, "day": r.day, "week": r.week, "locale": r.locale, "text": r.text,
                "source": r.source, "created_at": r.created_at,
                "data": r.data.and_then(|d| serde_json::from_str::<Value>(&d).ok()),
            })
        })
        .collect();
    Ok(axum::Json(json!({ "items": items, "next_cursor": next })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dst_days_have_23_and_25_hours() {
        let tz = TimeZone::get("Europe/Berlin").unwrap();
        let bounds = |d| time::day_bounds(d, &tz).unwrap();
        assert_eq!(
            bounds(civil::date(2026, 3, 29)),
            ("2026-03-28T23:00:00Z".into(), "2026-03-29T22:00:00Z".into())
        );
        assert_eq!(
            bounds(civil::date(2026, 10, 25)),
            ("2026-10-24T22:00:00Z".into(), "2026-10-25T23:00:00Z".into())
        );
    }

    #[test]
    fn validates_length() {
        assert_eq!(validate(&json!({"text": " Hi. "})), Ok("Hi.".into()));
        assert!(validate(&json!({"text": ""})).is_err());
        assert!(validate(&json!({"text": "x".repeat(401)})).is_err());
    }
}
