// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Personal perks (ADR 0017): talents, consumables, the wheel of fortune, pet abilities, and the
//! bonus a completion and a shop price get from them, the party's buildings and its event.

use axum::{
    Router,
    extract::{Path, State},
    response::IntoResponse,
    routing::{delete, post, put},
};
use jiff::{SignedDuration, Timestamp, tz::TimeZone};
use serde_json::{Map, Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState,
    adventure::{active_event, building_level},
    auth::AuthUser,
    error::{AppError, AppResult},
    game, hero,
    items::{self, Rarity},
    me,
    rewards::{earn, spend},
    time,
};

/// Talents and their highest rank.
pub const TALENTS: [(&str, i64); 4] =
    [("diligence", 5), ("fortune", 5), ("luck", 3), ("thrift", 3)];
pub const TALENT_RESET_PRICE: i64 = 200;
/// Consumables: key, emoji, base price.
pub const CONSUMABLES: [(&str, &str, i64); 3] = [
    ("xp_potion", "🧪", 80),
    ("gold_charm", "🪙", 60),
    ("lucky_clover", "🍀", 50),
];
const MAX_BONUS: i64 = 100;
const MAX_PRICE_CUT: i64 = 50;
const MAX_COMBO: i64 = 5;

pub fn routes() -> Router<AppState> {
    Router::new()
        .route("/talents/{key}", put(raise_talent))
        .route("/talents", delete(reset_talents))
        .route("/consumables/{key}/buy", post(buy_consumable))
        .route("/consumables/{key}/use", post(use_consumable))
        .route("/wheel", post(spin))
}

/// Bonuses of one completion for the completer.
#[derive(Default, Debug)]
pub struct Boost {
    pub xp_pct: i64,
    pub gold_pct: i64,
    /// Extra percentage points of item drop chance.
    pub drop: u32,
    /// Extra boss damage in percent.
    pub boss_pct: i64,
    pub sources: Vec<Value>,
}

impl Boost {
    fn add(&mut self, source: &str, xp: i64, gold: i64) {
        if xp > 0 || gold > 0 {
            self.xp_pct += xp;
            self.gold_pct += gold;
            self.sources
                .push(json!({ "source": source, "xp_pct": xp, "gold_pct": gold }));
        }
    }

    pub fn xp(&self, amount: i64) -> i64 {
        amount + amount * self.xp_pct.min(MAX_BONUS) / 100
    }

    pub fn gold(&self, amount: i64) -> i64 {
        amount + amount * self.gold_pct.min(MAX_BONUS) / 100
    }
}

async fn ranks(db: &mut SqliteConnection, user_id: &str) -> AppResult<Map<String, Value>> {
    Ok(
        sqlx::query!("SELECT key, rank FROM talents WHERE user_id = ?", user_id)
            .fetch_all(db)
            .await?
            .into_iter()
            .map(|t| (t.key, json!(t.rank)))
            .collect(),
    )
}

fn rank(ranks: &Map<String, Value>, key: &str) -> i64 {
    ranks.get(key).and_then(Value::as_i64).unwrap_or(0)
}

/// Ability strength of a pet by its stage: 0 for a baby.
pub fn pet_power(stage: &str) -> i64 {
    match stage {
        "young" => 1,
        "adult" => 2,
        "legendary" => 3,
        _ => 0,
    }
}

/// The member's pet species and power while it is content or happy.
async fn working_pet(
    db: &mut SqliteConnection,
    user_id: &str,
    party_id: &str,
    tz: &TimeZone,
    now: Timestamp,
) -> AppResult<Option<(String, i64)>> {
    let Some(pet) = sqlx::query!(
        "SELECT p.species, p.fed_until, u.xp FROM pets p JOIN users u ON u.id = p.user_id WHERE p.user_id = ?",
        user_id
    )
    .fetch_optional(&mut *db)
    .await?
    else {
        return Ok(None);
    };
    let today = now.to_zoned_datetime(tz.clone()).date();
    let idle = hero::party_idle_days(db, party_id, tz, today).await?;
    let fed = pet
        .fed_until
        .and_then(|f| f.parse::<Timestamp>().ok())
        .is_some_and(|f| f > now);
    let power = pet_power(game::pet_stage(game::level_for_xp(pet.xp)));
    let working = matches!(game::pet_mood(idle, fed), "content" | "happy");
    Ok((working && power > 0).then_some((pet.species, power)))
}

/// Everything that raises the completer's share; uses up their active consumables.
pub async fn completion_boost(
    tx: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    now: Timestamp,
) -> AppResult<Boost> {
    let mut boost = Boost::default();
    let tz = crate::party::time_zone(tx, party_id).await?;
    let ranks = ranks(tx, user_id).await?;
    boost.add(
        "talent",
        2 * rank(&ranks, "diligence"),
        4 * rank(&ranks, "fortune"),
    );
    boost.drop += 3 * u32::try_from(rank(&ranks, "luck")).unwrap_or(0);
    let library = building_level(tx, party_id, "library").await?;
    let tavern = building_level(tx, party_id, "tavern").await?;
    boost.add("building", 2 * library, 3 * tavern);
    let mut combo_hours = 2;
    if let Some((species, power)) = working_pet(tx, user_id, party_id, &tz, now).await? {
        match species.as_str() {
            "dog" => boost.add("pet", 5 * power, 0),
            "cat" => boost.add("pet", 0, 5 * power),
            "owl" => boost.drop += 3 * u32::try_from(power).unwrap_or(0),
            "dragon" => boost.boss_pct += 10 * power,
            "turtle" => combo_hours += power,
            _ => {}
        }
    }
    let since = time::fmt(now - SignedDuration::from_hours(combo_hours));
    let combo = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM xp_awards WHERE user_id = ? AND reason = 'completed' AND created_at >= ?"#,
        user_id,
        since
    )
    .fetch_one(&mut *tx)
    .await?;
    boost.add("combo", 5 * combo.min(MAX_COMBO), 0);
    for key in sqlx::query_scalar!(
        "UPDATE consumables SET active = 0 WHERE user_id = ? AND active = 1 RETURNING key",
        user_id
    )
    .fetch_all(&mut *tx)
    .await?
    {
        match key.as_str() {
            "xp_potion" => boost.add(&key, 50, 0),
            "gold_charm" => boost.add(&key, 0, 50),
            "lucky_clover" => boost.drop += 20,
            _ => {}
        }
    }
    if let Some((kind, ..)) = active_event(tx, party_id, &time::fmt(now)).await? {
        match kind.as_str() {
            "blessing" => boost.add(&kind, 50, 0),
            "golden_hour" => boost.add(&kind, 0, 100),
            "meteor_shower" => boost.drop += 15,
            _ => {}
        }
    }
    Ok(boost)
}

/// A shop price after the thrift talent, a fox and a wandering merchant.
pub async fn price(db: &mut SqliteConnection, user: &AuthUser, base: i64) -> AppResult<i64> {
    let mut cut = 5 * rank(&ranks(db, &user.id).await?, "thrift");
    if let Some(party_id) = &user.party_id {
        let tz = crate::party::time_zone(db, party_id).await?;
        let now = time::now();
        if let Some(("fox", power)) = working_pet(db, &user.id, party_id, &tz, now)
            .await?
            .as_ref()
            .map(|(s, p)| (s.as_str(), *p))
        {
            cut += 5 * power;
        }
        if active_event(db, party_id, &time::fmt(now))
            .await?
            .is_some_and(|(kind, ..)| kind == "wandering_merchant")
        {
            cut += 30;
        }
    }
    Ok(base - base * cut.min(MAX_PRICE_CUT) / 100)
}

/// Whether the member may spin the wheel: a quest today and no spin yet.
async fn wheel_ready(
    db: &mut SqliteConnection,
    user_id: &str,
    tz: &TimeZone,
) -> AppResult<(bool, String)> {
    let today = time::now().to_zoned_datetime(tz.clone()).date();
    let day = today.to_string();
    let spun = sqlx::query_scalar!(
        "SELECT day FROM wheel_spins WHERE user_id = ? AND day = ?",
        user_id,
        day
    )
    .fetch_optional(&mut *db)
    .await?
    .is_some();
    let start = time::day_start(today, tz);
    let deeds = sqlx::query_scalar!(
        r#"SELECT COUNT(*) AS "n!: i64" FROM xp_awards WHERE user_id = ? AND quest_id IS NOT NULL AND created_at >= ?"#,
        user_id,
        start
    )
    .fetch_one(db)
    .await?;
    Ok((!spun && deeds > 0, day))
}

/// Talents, talent points, consumables and the wheel for `GET /me`.
pub async fn me_fields(
    db: &mut SqliteConnection,
    user_id: &str,
    xp: i64,
    time_zone: Option<&str>,
    obj: &mut Map<String, Value>,
) -> AppResult<()> {
    let ranks = ranks(db, user_id).await?;
    let spent: i64 = ranks.values().filter_map(Value::as_i64).sum();
    let points = i64::from(game::level_for_xp(xp)) - 1 - spent;
    let talents: Vec<Value> = TALENTS
        .iter()
        .map(|(key, max)| json!({ "key": key, "rank": rank(&ranks, key), "max": max }))
        .collect();
    let consumables: Vec<Value> = sqlx::query!(
        r#"SELECT key, count, active AS "active: bool" FROM consumables
           WHERE user_id = ? AND (count > 0 OR active = 1) ORDER BY key"#,
        user_id
    )
    .fetch_all(&mut *db)
    .await?
    .into_iter()
    .map(|c| json!({ "key": c.key, "count": c.count, "active": c.active }))
    .collect();
    let wheel = match time_zone.and_then(|t| TimeZone::get(t).ok()) {
        Some(tz) => wheel_ready(db, user_id, &tz).await?.0,
        None => false,
    };
    obj.insert("talents".into(), json!(talents));
    obj.insert("talent_points".into(), json!(points.max(0)));
    obj.insert("consumables".into(), json!(consumables));
    obj.insert("wheel_ready".into(), json!(wheel));
    Ok(())
}

// ---------- handlers ----------

/// `PUT /me/talents/{key}`
async fn raise_talent(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> AppResult<impl IntoResponse> {
    let max = TALENTS
        .iter()
        .find(|(k, _)| *k == key)
        .map(|(_, m)| *m)
        .ok_or_else(AppError::not_found)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    if me["talent_points"].as_i64().unwrap_or(0) < 1 {
        return Err(AppError::conflict("no_talent_points"));
    }
    if rank(&ranks(&mut tx, &user.id).await?, &key) >= max {
        return Err(AppError::conflict("talent_maxed"));
    }
    sqlx::query!(
        "INSERT INTO talents (user_id, key, rank) VALUES (?, ?, 1)
         ON CONFLICT (user_id, key) DO UPDATE SET rank = rank + 1",
        user.id,
        key
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// `DELETE /me/talents`
async fn reset_talents(
    State(state): State<AppState>,
    user: AuthUser,
) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    spend(&mut tx, &user.id, TALENT_RESET_PRICE).await?;
    sqlx::query!("DELETE FROM talents WHERE user_id = ?", user.id)
        .execute(&mut *tx)
        .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

async fn add_consumable(db: &mut SqliteConnection, user_id: &str, key: &str) -> AppResult<()> {
    sqlx::query!(
        "INSERT INTO consumables (user_id, key, count) VALUES (?, ?, 1)
         ON CONFLICT (user_id, key) DO UPDATE SET count = count + 1",
        user_id,
        key
    )
    .execute(db)
    .await?;
    Ok(())
}

/// `POST /me/consumables/{key}/buy`
async fn buy_consumable(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> AppResult<impl IntoResponse> {
    let base = CONSUMABLES
        .iter()
        .find(|(k, ..)| *k == key)
        .map(|(.., p)| *p)
        .ok_or_else(AppError::not_found)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let cost = price(&mut tx, &user, base).await?;
    spend(&mut tx, &user.id, cost).await?;
    add_consumable(&mut tx, &user.id, &key).await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// `POST /me/consumables/{key}/use`
async fn use_consumable(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let c = sqlx::query!(
        r#"SELECT count, active AS "active: bool" FROM consumables WHERE user_id = ? AND key = ?"#,
        user.id,
        key
    )
    .fetch_optional(&mut *tx)
    .await?;
    match c {
        Some(c) if c.active => return Err(AppError::conflict("already_active")),
        Some(c) if c.count > 0 => {}
        _ => return Err(AppError::conflict("none_left")),
    }
    sqlx::query!(
        "UPDATE consumables SET count = count - 1, active = 1 WHERE user_id = ? AND key = ?",
        user.id,
        key
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// A wheel prize for a roll in 0..100.
fn prize_for(roll: u32) -> (&'static str, i64) {
    match roll {
        0..30 => ("gold", 10),
        30..55 => ("gold", 25),
        55..65 => ("gold", 50),
        65..68 => ("gold", 100),
        68..75 => ("shield", 0),
        75..90 => ("consumable", 0),
        _ => ("item", 0),
    }
}

/// `POST /me/wheel`
async fn spin(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party()?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let tz = crate::party::time_zone(&mut tx, party_id).await?;
    let (ready, day) = wheel_ready(&mut tx, &user.id, &tz).await?;
    if !ready {
        return Err(AppError::conflict("wheel_not_ready"));
    }
    let prize = match prize_for(rand::random_range(0..100)) {
        ("gold", amount) => {
            earn(&mut tx, &user.id, amount).await?;
            json!({ "kind": "gold", "amount": amount })
        }
        ("shield", _) => {
            let added = sqlx::query!(
                "UPDATE users SET shields = shields + 1 WHERE id = ? AND shields < ?",
                user.id,
                game::MAX_SHIELDS
            )
            .execute(&mut *tx)
            .await?
            .rows_affected();
            if added == 1 {
                json!({ "kind": "shield" })
            } else {
                earn(&mut tx, &user.id, 50).await?;
                json!({ "kind": "gold", "amount": 50 })
            }
        }
        ("consumable", _) => {
            let key = CONSUMABLES[rand::random_range(0..CONSUMABLES.len())].0;
            add_consumable(&mut tx, &user.id, key).await?;
            json!({ "kind": "consumable", "key": key })
        }
        _ => {
            let rarity = if rand::random_range(0..4) == 0 {
                Rarity::Rare
            } else {
                Rarity::Common
            };
            let key = items::grant(&mut tx, party_id, &user.id, rarity).await?;
            json!({ "kind": "item", "key": key })
        }
    };
    let stored = prize.to_string();
    sqlx::query!(
        "INSERT INTO wheel_spins (user_id, day, prize) VALUES (?, ?, ?)",
        user.id,
        day,
        stored
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(json!({ "prize": prize, "me": me })))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bonuses_are_capped() {
        let mut b = Boost::default();
        b.add("combo", 25, 0);
        b.add("xp_potion", 50, 0);
        b.add("blessing", 50, 0);
        b.add("nothing", 0, 0);
        assert_eq!(b.sources.len(), 3);
        assert_eq!(b.xp(40), 80, "at most double");
        assert_eq!(b.gold(40), 40);
    }

    #[test]
    fn wheel_prizes_cover_every_roll() {
        assert_eq!(prize_for(0), ("gold", 10));
        assert_eq!(prize_for(67), ("gold", 100));
        assert_eq!(prize_for(99), ("item", 0));
        assert_eq!(pet_power("baby"), 0);
        assert_eq!(pet_power("legendary"), 3);
    }
}
