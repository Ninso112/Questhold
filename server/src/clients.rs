// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! What other clients see (ADR 0018): the private link with its iCalendar subscription and kitchen
//! board, and the monthly statistics.

use std::collections::BTreeMap;
use std::fmt::Write as _;
use std::time::Duration;

use axum::{
    Router,
    extract::{Path, Query, State},
    http::{StatusCode, header},
    response::IntoResponse,
    routing::get,
};
use fluent_bundle::FluentValue;
use jiff::{SignedDuration, Timestamp, ToSpan, civil::Date};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    adventure::active_event,
    auth::{AuthUser, ClientIp, random_token, sha256_hex},
    error::{AppError, AppResult},
    features::{self, Feature},
    i18n,
    play::{iso_week, texts_for},
    time,
};

/// `/me/link`.
pub fn me_routes() -> Router<AppState> {
    Router::new().route(
        "/link",
        get(link_state).post(create_link).delete(delete_link),
    )
}

/// `/calendar/{token}.ics` and `/board/{token}`, outside the API and without login.
pub fn public_routes() -> Router<AppState> {
    Router::new()
        .route("/calendar/{file}", get(calendar))
        .route("/board/{token}", get(board))
}

/// `/party/stats/monthly`.
pub fn party_routes() -> Router<AppState> {
    Router::new().route("/stats/monthly", get(monthly))
}

// ---------- the private link ----------

async fn link_state(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let created = sqlx::query_scalar!(
        "SELECT created_at FROM links WHERE user_id = ? AND party_id = ?",
        user.id,
        party_id
    )
    .fetch_optional(&state.db)
    .await?;
    Ok(axum::Json(
        json!({ "active": created.is_some(), "created_at": created }),
    ))
}

async fn create_link(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let token = random_token();
    let (hash, now) = (sha256_hex(&token), time::now_str());
    sqlx::query!(
        "INSERT INTO links (user_id, party_id, token_hash, created_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id) DO UPDATE SET party_id = ?2, token_hash = ?3, created_at = ?4",
        user.id,
        party_id,
        hash,
        now
    )
    .execute(&state.db)
    .await?;
    let body = json!({
        "token": token,
        "calendar_path": format!("/calendar/{token}.ics"),
        "board_path": format!("/board/{token}"),
        "created_at": now,
    });
    Ok((StatusCode::CREATED, axum::Json(body)))
}

async fn delete_link(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    sqlx::query!("DELETE FROM links WHERE user_id = ?", user.id)
        .execute(&state.db)
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

/// The party and the member's language behind a link, if it still counts.
async fn open_link(db: &mut SqliteConnection, token: &str) -> AppResult<(String, String)> {
    let hash = sha256_hex(token);
    sqlx::query!(
        // A link made in another party shows nothing after its member left.
        r#"SELECT l.party_id AS "party_id!", u.locale FROM links l JOIN users u ON u.id = l.user_id
           WHERE l.token_hash = ? AND u.party_id = l.party_id"#,
        hash
    )
    .fetch_optional(db)
    .await?
    .map(|r| (r.party_id, r.locale))
    .ok_or_else(AppError::not_found)
}

// ---------- iCalendar ----------

async fn calendar(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(file): Path<String>,
) -> AppResult<impl IntoResponse> {
    state
        .limiter
        .check(&format!("link:{ip}"), 60, Duration::from_secs(60))?;
    let token = file.strip_suffix(".ics").ok_or_else(AppError::not_found)?;
    let mut conn = state.db.acquire().await?;
    let (party_id, _) = open_link(&mut conn, token).await?;
    let quests = sqlx::query!(
        r#"SELECT id AS "id!", title, description, due_date AS "due_date!", due_time, due_at FROM quests
           WHERE party_id = ? AND status = 'open' AND due_date IS NOT NULL ORDER BY due_date, id"#,
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let stamp = ical_time(time::now());
    let mut out =
        String::from("BEGIN:VCALENDAR\r\nVERSION:2.0\r\nPRODID:-//Questhold//Questhold//EN\r\n");
    out.push_str("X-WR-CALNAME:Questhold\r\n");
    for q in quests {
        // Without a time, `due_at` is the end of the day: the quest is an all-day event.
        let timed = q.due_time.and(q.due_at);
        let (start, end) = match timed.as_deref().and_then(|t| t.parse::<Timestamp>().ok()) {
            Some(at) => (
                format!("DTSTART:{}", ical_time(at)),
                format!("DTEND:{}", ical_time(at + SignedDuration::from_mins(30))),
            ),
            None => {
                let day: Date = q.due_date.parse().map_err(|_| AppError::not_found())?;
                let next = day.checked_add(1.day()).unwrap_or(day);
                (
                    format!("DTSTART;VALUE=DATE:{}", day.strftime("%Y%m%d")),
                    format!("DTEND;VALUE=DATE:{}", next.strftime("%Y%m%d")),
                )
            }
        };
        let mut event = format!(
            "BEGIN:VEVENT\r\nUID:{}@questhold\r\nDTSTAMP:{stamp}\r\n{start}\r\n{end}\r\n",
            q.id
        );
        event.push_str(&fold(&format!("SUMMARY:{}", ical_text(&q.title))));
        if let Some(d) = q.description.filter(|d| !d.trim().is_empty()) {
            event.push_str(&fold(&format!("DESCRIPTION:{}", ical_text(&d))));
        }
        event.push_str("END:VEVENT\r\n");
        out.push_str(&event);
    }
    out.push_str("END:VCALENDAR\r\n");
    Ok((
        [
            (header::CONTENT_TYPE, "text/calendar; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
        ],
        out,
    ))
}

fn ical_time(ts: Timestamp) -> String {
    ts.strftime("%Y%m%dT%H%M%SZ").to_string()
}

/// RFC 5545 text: backslash, semicolon, comma and line breaks escaped.
fn ical_text(s: &str) -> String {
    s.replace('\\', "\\\\")
        .replace(';', "\\;")
        .replace(',', "\\,")
        .replace("\r\n", "\\n")
        .replace('\n', "\\n")
}

/// One content line, folded after 75 octets without splitting a character.
fn fold(line: &str) -> String {
    let mut out = String::new();
    let mut width = 0;
    for c in line.chars() {
        if width + c.len_utf8() > 75 {
            out.push_str("\r\n ");
            width = 1;
        }
        out.push(c);
        width += c.len_utf8();
    }
    out.push_str("\r\n");
    out
}

// ---------- the kitchen board ----------

async fn board(
    State(state): State<AppState>,
    ClientIp(ip): ClientIp,
    Path(token): Path<String>,
) -> AppResult<impl IntoResponse> {
    state
        .limiter
        .check(&format!("link:{ip}"), 60, Duration::from_secs(60))?;
    let mut conn = state.db.acquire().await?;
    let (party_id, lang) = open_link(&mut conn, &token).await?;
    let on = features::load(&mut conn, &party_id).await?;
    let tz = crate::party::time_zone(&mut conn, &party_id).await?;
    let now = time::now();
    let today = now.to_zoned_datetime(tz.clone()).date();
    let day = today.to_string();
    let party = sqlx::query_scalar!("SELECT name FROM parties WHERE id = ?", party_id)
        .fetch_one(&mut *conn)
        .await?;
    let due = sqlx::query!(
        r#"SELECT q.title, q.due_date AS "due_date!", u.display_name AS "assignee?"
           FROM quests q LEFT JOIN users u ON u.id = q.assignee_id
           WHERE q.party_id = ? AND q.status = 'open' AND q.due_date IS NOT NULL AND q.due_date <= ?
           ORDER BY q.due_date, q.due_time, q.id LIMIT 30"#,
        party_id,
        day
    )
    .fetch_all(&mut *conn)
    .await?;
    let shopping = sqlx::query_scalar!(
        "SELECT name FROM shopping_items WHERE party_id = ? AND checked_at IS NULL ORDER BY created_at LIMIT 30",
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let week = iso_week(today);
    let boss = sqlx::query!(
        "SELECT hp, damage, texts, defeated_at FROM bosses WHERE party_id = ? AND week = ?",
        party_id,
        week
    )
    .fetch_optional(&mut *conn)
    .await?
    .filter(|_| on.on(Feature::Boss));
    let event = active_event(&mut conn, &party_id, &time::fmt(now))
        .await?
        .filter(|_| on.on(Feature::Adventure));

    let t = |id: &str| esc(&i18n::message(&lang, id));
    let mut html = String::new();
    let _ = write!(
        html,
        "<!DOCTYPE html><html lang=\"{lang}\"><head><meta charset=\"utf-8\">\
         <meta name=\"viewport\" content=\"width=device-width, initial-scale=1\">\
         <meta http-equiv=\"refresh\" content=\"60\"><title>{party}</title><style>{STYLE}</style></head><body>\
         <h1>{party}</h1><p class=\"day\">{date}</p>",
        party = esc(&party),
        date = esc(&today.strftime("%Y-%m-%d").to_string()),
    );
    if let Some((kind, _, ends)) = event {
        let _ = write!(
            html,
            "<p class=\"event\">{} · {}</p>",
            t(&format!("board-event-{}", kind.replace('_', "-"))),
            // Until when, in the party's time.
            ends.parse::<Timestamp>()
                .map(|e| e
                    .to_zoned_datetime(tz.clone())
                    .strftime("%Y-%m-%d %H:%M")
                    .to_string())
                .unwrap_or(ends)
        );
    }
    let _ = write!(html, "<section><h2>{}</h2>", t("board-due"));
    if due.is_empty() {
        let _ = write!(html, "<p>{}</p>", t("board-nothing-due"));
    } else {
        html.push_str("<ul>");
        for q in &due {
            let late = if q.due_date < day {
                " class=\"late\""
            } else {
                ""
            };
            let who = q
                .assignee
                .as_deref()
                .map(|a| format!(" <span>· {}</span>", esc(a)))
                .unwrap_or_default();
            let _ = write!(html, "<li{late}>{}{who}</li>", esc(&q.title));
        }
        html.push_str("</ul>");
    }
    html.push_str("</section>");
    if let Some(b) = boss {
        let texts: Value = serde_json::from_str(&b.texts).unwrap_or_default();
        let name = texts_for(&texts, &lang)["name"]
            .as_str()
            .unwrap_or_default()
            .to_owned();
        let left = (b.hp - b.damage).max(0);
        let line = if b.defeated_at.is_some() {
            i18n::message_with(
                &lang,
                "board-boss-defeated",
                &[("name", FluentValue::from(name))],
            )
        } else {
            i18n::message_with(
                &lang,
                "board-boss",
                &[
                    ("name", FluentValue::from(name)),
                    ("left", left.into()),
                    ("hp", b.hp.into()),
                ],
            )
        };
        let _ = write!(
            html,
            "<section><h2>{}</h2><p>{}</p><progress max=\"{}\" value=\"{left}\"></progress></section>",
            t("board-boss-title"),
            esc(&line),
            b.hp
        );
    }
    if on.on(Feature::Shopping) {
        let _ = write!(html, "<section><h2>{}</h2>", t("board-shopping"));
        if shopping.is_empty() {
            let _ = write!(html, "<p>{}</p>", t("board-shopping-empty"));
        } else {
            html.push_str("<ul>");
            for item in &shopping {
                let _ = write!(html, "<li>{}</li>", esc(item));
            }
            html.push_str("</ul>");
        }
        html.push_str("</section>");
    }
    html.push_str("</body></html>");
    Ok((
        [
            (header::CONTENT_TYPE, "text/html; charset=utf-8"),
            (header::CACHE_CONTROL, "no-store"),
            // Nothing but the page itself: no script, no outside resources.
            (
                header::CONTENT_SECURITY_POLICY,
                "default-src 'none'; style-src 'unsafe-inline'",
            ),
            (header::REFERRER_POLICY, "no-referrer"),
        ],
        html,
    ))
}

const STYLE: &str = "body{font-family:sans-serif;margin:2rem;background:#1b1a22;color:#eee;font-size:1.3rem}\
h1{margin:0}.day{color:#aaa}.event{background:#5b4a00;padding:.5rem 1rem;border-radius:.5rem}\
section{margin-top:1.5rem}ul{padding-left:1.2rem}li{margin:.3rem 0}li span{color:#aaa}\
.late{color:#ff8a80}progress{width:100%;height:1rem}";

fn esc(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
        .replace('\'', "&#39;")
}

// ---------- monthly statistics ----------

#[derive(Deserialize)]
struct MonthlyQuery {
    months: Option<i64>,
}

async fn monthly(
    State(state): State<AppState>,
    user: AuthUser,
    Query(q): Query<MonthlyQuery>,
) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let months = q.months.unwrap_or(12);
    if !(1..=24).contains(&months) {
        return Err(AppError::invalid("months", "out_of_range"));
    }
    let keys = month_keys(
        time::now()
            .to_zoned_datetime(jiff::tz::TimeZone::UTC)
            .date(),
        months,
    );
    let since = format!("{}-01T00:00:00Z", keys[0]);
    let mut conn = state.db.acquire().await?;
    let members = sqlx::query_scalar!(
        r#"SELECT id AS "id!" FROM users WHERE party_id = ? ORDER BY joined_at, id"#,
        party_id
    )
    .fetch_all(&mut *conn)
    .await?;
    let awards = sqlx::query!(
        r#"SELECT substr(a.created_at, 1, 7) AS "month!: String", a.user_id AS "user_id!",
                  SUM(a.amount) AS "xp!: i64", SUM(a.reason = 'completed') AS "completed!: i64"
           FROM xp_awards a JOIN quests q ON q.id = a.quest_id
           WHERE q.party_id = ? AND a.created_at >= ? GROUP BY 1, 2"#,
        party_id,
        since
    )
    .fetch_all(&mut *conn)
    .await?;
    let categories = sqlx::query!(
        r#"SELECT substr(c.completed_at, 1, 7) AS "month!: String", q.category, COUNT(*) AS "n!: i64"
           FROM quest_completions c JOIN quests q ON q.id = c.quest_id
           WHERE q.party_id = ? AND c.completed_at >= ? GROUP BY 1, 2"#,
        party_id,
        since
    )
    .fetch_all(&mut *conn)
    .await?;
    let mut per: BTreeMap<(String, String), (i64, i64)> = BTreeMap::new();
    for a in awards {
        per.insert((a.month, a.user_id), (a.xp, a.completed));
    }
    let mut cats: BTreeMap<String, BTreeMap<String, i64>> = BTreeMap::new();
    for c in categories {
        cats.entry(c.month).or_default().insert(c.category, c.n);
    }
    let out: Vec<Value> = keys
        .iter()
        .map(|month| {
            let members: Vec<Value> = members
                .iter()
                .map(|id| {
                    let (xp, done) = per.get(&(month.clone(), id.clone())).copied().unwrap_or_default();
                    json!({ "user_id": id, "xp": xp, "quests_completed": done })
                })
                .collect();
            json!({ "month": month, "members": members, "categories": cats.remove(month).unwrap_or_default() })
        })
        .collect();
    Ok(axum::Json(json!({ "months": out })))
}

/// The last `n` months as `YYYY-MM`, oldest first, ending with the month of `today`.
fn month_keys(today: Date, n: i64) -> Vec<String> {
    let first = today.first_of_month();
    (0..n)
        .rev()
        .filter_map(|back| first.checked_sub(back.months()).ok())
        .map(|d| d.strftime("%Y-%m").to_string())
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn calendar_text_is_escaped_and_folded() {
        assert_eq!(ical_text("a,b;c\\d\ne"), "a\\,b\\;c\\\\d\\ne");
        let long = format!("SUMMARY:{}", "ä".repeat(60));
        let folded = fold(&long);
        assert!(folded.split("\r\n").all(|l| l.len() <= 75), "{folded}");
        assert_eq!(folded.replace("\r\n ", ""), format!("{long}\r\n"));
    }

    #[test]
    fn months_end_with_this_one() {
        let d: Date = "2026-02-17".parse().unwrap();
        assert_eq!(month_keys(d, 3), ["2025-12", "2026-01", "2026-02"]);
    }

    #[test]
    fn html_is_escaped() {
        assert_eq!(
            esc("<b>\"Tom & Jerry's\"</b>"),
            "&lt;b&gt;&quot;Tom &amp; Jerry&#39;s&quot;&lt;/b&gt;"
        );
    }
}
