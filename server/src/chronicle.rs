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
    i18n,
    quests::{check_limit, page},
    story::{self, Source},
    style::Style,
    time,
};

const PROMPT: &str = include_str!("../prompts/chronicle.v1.md");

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

/// Writes the chronicle text; never fails because of the AI (template instead).
pub async fn write(
    state: &AppState,
    party_id: &str,
    style: &Style,
    locale: &str,
    day: &Day,
) -> AppResult<(String, Source)> {
    let fallback = || {
        if day.names.is_empty() {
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
        }
    };
    if !state.ai.enabled() {
        return Ok((fallback(), Source::Fallback));
    }
    if !story::reserve(state, party_id).await? {
        return Ok((fallback(), Source::LimitReached));
    }
    match state
        .ai
        .generate(&prompt(state, style, locale, day), validate)
        .await
    {
        Ok(text) => Ok((text, Source::Ai)),
        Err(e) => {
            tracing::warn!(error = %e, "chronicle generation failed; using a template");
            Ok((fallback(), Source::Fallback))
        }
    }
}

fn prompt(state: &AppState, style: &Style, locale: &str, day: &Day) -> Prompt {
    Prompt {
        system: PROMPT
            .replace("{language}", locale)
            .replace("{style}", &state.styles.instructions(style)),
        user: format!(
            "Write the chronicle of this day.\n\n<day_data>\n{}\n</day_data>",
            story::as_data(&day.data)
        ),
        schema: json!({
            "type": "object",
            "properties": { "text": { "type": "string" } },
            "required": ["text"],
            "additionalProperties": false,
        }),
    }
}

fn validate(v: &Value) -> Result<String, String> {
    let text = v["text"]
        .as_str()
        .map(str::trim)
        .filter(|s| !s.is_empty())
        .ok_or("`text` must be a non-empty string")?;
    if text.chars().count() > 400 {
        return Err("`text` is longer than 400 characters".into());
    }
    Ok(text.to_owned())
}

/// UTC bounds of a local day; DST days are 23 or 25 hours long.
fn day_bounds(date: civil::Date, tz: &TimeZone) -> Option<(String, String)> {
    let start = date.to_zoned_datetime(tz.clone()).ok()?;
    let end = date.tomorrow().ok()?.to_zoned_datetime(tz.clone()).ok()?;
    Some((time::fmt(start.timestamp()), time::fmt(end.timestamp())))
}

/// Writes every chronicle that is due at `now` and not written yet; returns how many were written.
/// A day missed entirely (server down all evening) is not written afterwards.
pub async fn run_due(state: &AppState, now: Timestamp) -> AppResult<usize> {
    let parties =
        sqlx::query!("SELECT id, time_zone, chronicle_time, chronicle_when_empty FROM parties")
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
         AND locale NOT IN (SELECT locale FROM chronicles WHERE party_id = ? AND day = ?)",
        party_id,
        party_id,
        today
    )
    .fetch_all(&state.db)
    .await?;
    if missing.is_empty() {
        return Ok(0);
    }
    let (from, to) = day_bounds(date, &tz).ok_or_else(AppError::internal)?;
    let day = day(state, party_id, &from, &to).await?;
    let style = crate::style::party_style(state, party_id).await?.style;
    for locale in &missing {
        let (text, source) = if day.names.is_empty() && when_empty == "skip" {
            (None, "skipped")
        } else {
            let (text, source) = write(state, party_id, &style, locale, &day).await?;
            (
                Some(text),
                if source == Source::Ai {
                    "ai"
                } else {
                    "fallback"
                },
            )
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

pub fn routes() -> Router<AppState> {
    Router::new().route("/", get(list))
}

#[derive(Deserialize)]
struct ListQuery {
    limit: Option<i64>,
    /// The `day` of the last item of the previous page.
    cursor: Option<String>,
}

/// `GET /party/chronicles`: newest first, one per day, in the user's language where available.
async fn list(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<ListQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let limit = check_limit(q.limit)?;
    if q.cursor.as_deref().is_some_and(|c| !time::valid_date(c)) {
        return Err(AppError::invalid("cursor", "invalid"));
    }
    let locale = sqlx::query_scalar!("SELECT locale FROM users WHERE id = ?", user.id)
        .fetch_one(&state.db)
        .await?;
    let fetch = limit + 1;
    let rows = sqlx::query!(
        r#"SELECT day AS "day!", locale AS "locale!", text AS "text!", source AS "source!", created_at AS "created_at!"
           FROM (SELECT *, ROW_NUMBER() OVER (
                     PARTITION BY day ORDER BY locale = ?1 DESC, locale = 'en' DESC, locale) AS rank
                 FROM chronicles
                 WHERE party_id = ?2 AND source != 'skipped' AND (?3 IS NULL OR day < ?3))
           WHERE rank = 1 ORDER BY day DESC LIMIT ?4"#,
        locale,
        party_id,
        q.cursor,
        fetch
    )
    .fetch_all(&state.db)
    .await?;
    let (rows, next) = page(rows, limit, |r| r.day.clone());
    let items: Vec<_> = rows
        .into_iter()
        .map(|r| {
            json!({ "day": r.day, "locale": r.locale, "text": r.text, "source": r.source, "created_at": r.created_at })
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
        let bounds = |d| day_bounds(d, &tz).unwrap();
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
