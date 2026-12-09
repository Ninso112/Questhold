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
    features::{Feature, Features},
    game, hero,
    items::{self, Rarity},
    me,
    rewards::{earn, spend},
    time,
};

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
        amount + amount * self.xp_pct.min(game::MAX_BONUS_PCT) / 100
    }

    pub fn gold(&self, amount: i64) -> i64 {
        amount + amount * self.gold_pct.min(game::MAX_BONUS_PCT) / 100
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

/// Everything that raises the completer's share; uses up their active consumables. Only the
/// systems in `on` count; consumables wait while the party plays without perks.
pub async fn completion_boost(
    tx: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    on: Features,
    now: Timestamp,
) -> AppResult<Boost> {
    let mut boost = Boost::default();
    let tz = crate::party::time_zone(tx, party_id).await?;
    if on.on(Feature::Perks) {
        let ranks = ranks(tx, user_id).await?;
        boost.add(
            "talent",
            game::DILIGENCE_XP_PCT * rank(&ranks, "diligence"),
            game::FORTUNE_GOLD_PCT * rank(&ranks, "fortune"),
        );
        boost.drop += game::LUCK_DROP * u32::try_from(rank(&ranks, "luck")).unwrap_or(0);
    }
    if on.on(Feature::Adventure) {
        let library = building_level(tx, party_id, "library").await?;
        let tavern = building_level(tx, party_id, "tavern").await?;
        boost.add(
            "building",
            game::LIBRARY_XP_PCT * library,
            game::TAVERN_GOLD_PCT * tavern,
        );
    }
    let mut combo_hours = game::COMBO_HOURS;
    let pet = if on.on(Feature::Pets) {
        working_pet(tx, user_id, party_id, &tz, now).await?
    } else {
        None
    };
    if let Some((species, power)) = pet {
        match species.as_str() {
            "dog" => boost.add("pet", game::DOG_XP_PCT * power, 0),
            "cat" => boost.add("pet", 0, game::CAT_GOLD_PCT * power),
            "owl" => boost.drop += game::OWL_DROP * u32::try_from(power).unwrap_or(0),
            "dragon" => boost.boss_pct += game::DRAGON_BOSS_PCT * power,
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
    boost.add("combo", game::COMBO_PCT * combo.min(game::MAX_COMBO), 0);
    let used = if on.on(Feature::Perks) {
        sqlx::query_scalar!(
            "UPDATE consumables SET active = 0 WHERE user_id = ? AND active = 1 RETURNING key",
            user_id
        )
        .fetch_all(&mut *tx)
        .await?
    } else {
        vec![]
    };
    for key in used {
        match key.as_str() {
            "xp_potion" => boost.add(&key, game::XP_POTION_PCT, 0),
            "gold_charm" => boost.add(&key, 0, game::GOLD_CHARM_PCT),
            "lucky_clover" => boost.drop += game::CLOVER_DROP,
            _ => {}
        }
    }
    let event = if on.on(Feature::Adventure) {
        active_event(tx, party_id, &time::fmt(now)).await?
    } else {
        None
    };
    if let Some((kind, ..)) = event {
        match kind.as_str() {
            "blessing" => boost.add(&kind, game::BLESSING_XP_PCT, 0),
            "golden_hour" => boost.add(&kind, 0, game::GOLDEN_HOUR_GOLD_PCT),
            "meteor_shower" => boost.drop += game::METEOR_DROP,
            _ => {}
        }
    }
    Ok(boost)
}

/// A shop price after the thrift talent, a fox and a wandering merchant.
pub async fn price(db: &mut SqliteConnection, user: &AuthUser, base: i64) -> AppResult<i64> {
    let on = user.features;
    let mut cut = 0;
    if on.on(Feature::Perks) {
        cut += game::THRIFT_CUT_PCT * rank(&ranks(db, &user.id).await?, "thrift");
    }
    if let Some(party_id) = &user.party_id {
        let tz = crate::party::time_zone(db, party_id).await?;
        let now = time::now();
        let pet = if on.on(Feature::Pets) {
            working_pet(db, &user.id, party_id, &tz, now).await?
        } else {
            None
        };
        if let Some(("fox", power)) = pet.as_ref().map(|(s, p)| (s.as_str(), *p)) {
            cut += game::FOX_CUT_PCT * power;
        }
        if on.on(Feature::Adventure)
            && active_event(db, party_id, &time::fmt(now))
                .await?
                .is_some_and(|(kind, ..)| kind == "wandering_merchant")
        {
            cut += game::MERCHANT_CUT_PCT;
        }
    }
    Ok(base - base * cut.min(game::MAX_PRICE_CUT_PCT) / 100)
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
    let talents: Vec<Value> = game::TALENTS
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
    user.features.require(Feature::Perks)?;
    let max = game::TALENTS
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
    user.features.require(Feature::Perks)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    spend(&mut tx, &user.id, game::TALENT_RESET_PRICE).await?;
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
    user.features.require(Feature::Perks)?;
    let base = game::CONSUMABLES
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
    user.features.require(Feature::Perks)?;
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

/// `POST /me/wheel`
async fn spin(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let party_id = user.party_with(Feature::Perks)?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let tz = crate::party::time_zone(&mut tx, party_id).await?;
    let (ready, day) = wheel_ready(&mut tx, &user.id, &tz).await?;
    if !ready {
        return Err(AppError::conflict("wheel_not_ready"));
    }
    let prize = match game::wheel_prize(rand::random_range(0..100)) {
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
                earn(&mut tx, &user.id, game::WHEEL_SHIELD_GOLD).await?;
                json!({ "kind": "gold", "amount": game::WHEEL_SHIELD_GOLD })
            }
        }
        ("consumable", _) => {
            let key = game::CONSUMABLES[rand::random_range(0..game::CONSUMABLES.len())].0;
            add_consumable(&mut tx, &user.id, key).await?;
            json!({ "kind": "consumable", "key": key })
        }
        _ => {
            let rarity = if rand::random_range(0..game::WHEEL_RARE_ODDS) == 0 {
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
        // Gold bonuses are capped alike, and apply to the award before the XP bonus (audit B1).
        b.add("gold_potion", 0, 80);
        b.add("pet", 0, 50);
        assert_eq!(b.gold(40), 80, "at most double");
    }

    #[test]
    fn wheel_prizes_cover_every_roll() {
        assert_eq!(game::wheel_prize(0), ("gold", 10));
        assert_eq!(game::wheel_prize(67), ("gold", 100));
        assert_eq!(game::wheel_prize(99), ("item", 0));
        assert_eq!(pet_power("baby"), 0);
        assert_eq!(pet_power("legendary"), 3);
    }
}
