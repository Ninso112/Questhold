// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Party goals (ADR 0017): seasons, the campaign, weekly guild orders, buildings, rare events and
//! duels, and `GET /party/adventure` that shows them together.

mod buildings;
mod campaign;
mod duels;
mod events;
mod orders;
mod seasons;

pub use buildings::*;
pub use campaign::*;
pub use duels::*;
pub use events::*;
use orders::*;
pub use seasons::*;

use axum::{
    Router,
    extract::State,
    response::IntoResponse,
    routing::{delete, get, post},
};
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{AppState, auth::AuthUser, error::AppResult, features::Feature, play::texts_for, time};

const PROMPT: &str = include_str!("../../prompts/campaign.v1.md");
const TEMPLATE_CHAPTERS: i64 = 5;
const ORDER_KEYS: [&str; 8] = [
    "quests", "hard", "helped", "rooms", "kitchen", "cleaning", "laundry", "garden",
];

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/adventure", get(adventure))
        .route("/buildings/{key}/donate", post(donate))
        .route("/duels", get(list_duels).post(challenge))
        .route("/duels/{id}", delete(withdraw))
        .route("/duels/{id}/accept", post(accept))
        .route("/duels/{id}/decline", post(decline))
}

// ---------- shared helpers ----------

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

/// A stable hash (FNV-1a) of a seed, for picks that must not change between runs.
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
    let tz = crate::party::time_zone(tx, party_id).await?;
    let now = time::now();
    check_season(tx, party_id, &tz, now).await?;
    check_orders(tx, party_id, &tz, now).await?;
    advance_campaign(tx, party_id, xp, ai).await
}

// ---------- the adventure ----------

async fn adventure_json(
    state: &AppState,
    db: &mut SqliteConnection,
    user: &AuthUser,
) -> AppResult<Value> {
    let party_id = user.party_with(Feature::Adventure)?;
    let tz = crate::party::time_zone(db, party_id).await?;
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
    Ok(json!({
        "season": season_json(db, party_id, &tz, now).await?,
        "campaign": campaign,
        "orders": orders_json(db, party_id, &tz, now).await?,
        "buildings": buildings_json(db, party_id).await?,
        "event": event,
        "duels": duels_json(db, party_id).await?,
    }))
}

/// Running duels, then the last 10 ended ones.
async fn duels_json(db: &mut SqliteConnection, party_id: &str) -> AppResult<Vec<Value>> {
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
    Ok(duels)
}

/// `GET /party/adventure`
async fn adventure(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let body = adventure_json(&state, &mut tx, &user).await?;
    tx.commit().await?;
    Ok(axum::Json(body))
}

/// `GET /party/duels`
async fn list_duels(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Duels)?;
    let mut conn = state.db.acquire().await?;
    Ok(axum::Json(
        json!({ "items": duels_json(&mut conn, party_id).await? }),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use jiff::civil::Date;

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
        let a = pick_orders("party", "2026-W50", true);
        assert_eq!(a.len(), 3);
        assert_eq!(a, pick_orders("party", "2026-W50", true));
        let mut unique = a.clone();
        unique.sort_unstable();
        unique.dedup();
        assert_eq!(unique.len(), 3);
        assert!(
            (1..20)
                .all(|w| !pick_orders("party", &format!("2026-W{w:02}"), false).contains(&"rooms")),
            "no room order without rooms"
        );
        assert!(
            (1..20).any(|w| pick_orders("party", &format!("2026-W{w:02}"), true) != a),
            "orders change from week to week"
        );
    }

    #[test]
    fn chapters_validate() {
        assert!(validate_chapter(&json!({ "title": "One", "text": "Two" })).is_ok());
        assert!(validate_chapter(&json!({ "title": "a\nb", "text": "Two" })).is_err());
    }
}
