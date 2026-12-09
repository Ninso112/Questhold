// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Items and pets (ADR 0014): the item catalogue, drops on completion, the shop, the showcase in
//! the profile, and the member's pet. All of it is cosmetic.

use axum::{
    extract::{Path, State},
    http::HeaderMap,
    response::IntoResponse,
};
use serde::Deserialize;
use serde_json::{Value, json};
use sqlx::SqliteConnection;

use crate::{
    AppState, activity,
    auth::AuthUser,
    error::{AppError, AppResult, Json},
    game::{self, Difficulty},
    i18n, me,
    rewards::{earn, spend},
    time,
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Rarity {
    Common,
    Rare,
    Epic,
    Legendary,
}

impl Rarity {
    fn as_str(self) -> &'static str {
        match self {
            Self::Common => "common",
            Self::Rare => "rare",
            Self::Epic => "epic",
            Self::Legendary => "legendary",
        }
    }

    /// Gold for an item found twice.
    fn value(self) -> i64 {
        match self {
            Self::Common => 20,
            Self::Rare => 50,
            Self::Epic => 120,
            Self::Legendary => 300,
        }
    }
}

pub struct Item {
    pub key: &'static str,
    pub emoji: &'static str,
    pub rarity: Rarity,
    /// Price in the shop; `None` for items that only drop.
    pub price: Option<i64>,
}

use Rarity::{Common, Epic, Legendary, Rare};

pub const CATALOG: [Item; 20] = [
    Item {
        key: "wooden_spoon",
        emoji: "🥄",
        rarity: Common,
        price: None,
    },
    Item {
        key: "lucky_sock",
        emoji: "🧦",
        rarity: Common,
        price: None,
    },
    Item {
        key: "potted_fern",
        emoji: "🪴",
        rarity: Common,
        price: None,
    },
    Item {
        key: "rubber_duck",
        emoji: "🦆",
        rarity: Common,
        price: Some(60),
    },
    Item {
        key: "tea_mug",
        emoji: "🍵",
        rarity: Common,
        price: Some(50),
    },
    Item {
        key: "top_hat",
        emoji: "🎩",
        rarity: Common,
        price: Some(150),
    },
    Item {
        key: "silver_sponge",
        emoji: "🧽",
        rarity: Rare,
        price: None,
    },
    Item {
        key: "enchanted_broom",
        emoji: "🧹",
        rarity: Rare,
        price: None,
    },
    Item {
        key: "compass",
        emoji: "🧭",
        rarity: Rare,
        price: None,
    },
    Item {
        key: "telescope",
        emoji: "🔭",
        rarity: Rare,
        price: None,
    },
    Item {
        key: "lantern",
        emoji: "🏮",
        rarity: Rare,
        price: Some(200),
    },
    Item {
        key: "guitar",
        emoji: "🎸",
        rarity: Rare,
        price: Some(300),
    },
    Item {
        key: "magic_wand",
        emoji: "🪄",
        rarity: Epic,
        price: None,
    },
    Item {
        key: "crown",
        emoji: "👑",
        rarity: Epic,
        price: None,
    },
    Item {
        key: "shield_of_order",
        emoji: "🛡️",
        rarity: Epic,
        price: None,
    },
    Item {
        key: "crystal_ball",
        emoji: "🔮",
        rarity: Epic,
        price: Some(600),
    },
    Item {
        key: "golden_trophy",
        emoji: "🏆",
        rarity: Legendary,
        price: None,
    },
    Item {
        key: "rainbow",
        emoji: "🌈",
        rarity: Legendary,
        price: None,
    },
    Item {
        key: "star_of_home",
        emoji: "🌟",
        rarity: Legendary,
        price: None,
    },
    Item {
        key: "dragon_scale",
        emoji: "🐲",
        rarity: Legendary,
        price: None,
    },
];

pub fn item(key: &str) -> Option<&'static Item> {
    CATALOG.iter().find(|i| i.key == key)
}

/// Drop chance in percent for the completer.
fn drop_chance(difficulty: Difficulty, cursed: bool) -> u32 {
    let base = match difficulty {
        Difficulty::Trivial => 1,
        Difficulty::Easy => 3,
        Difficulty::Medium => 6,
        Difficulty::Hard => 12,
        Difficulty::Epic => 30,
    };
    base + if cursed { 10 } else { 0 }
}

/// Rarity for a roll in 0..100; legendary only from epic quests.
fn rarity_for(roll: u32, difficulty: Difficulty) -> Rarity {
    match roll {
        0..60 => Common,
        60..88 => Rare,
        88..98 => Epic,
        _ if difficulty == Difficulty::Epic => Legendary,
        _ => Epic,
    }
}

/// Maybe gives the completer an item; `luck` adds percentage points (ADR 0017).
pub async fn roll_drop(
    tx: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    difficulty: Difficulty,
    cursed: bool,
    luck: u32,
) -> AppResult<()> {
    if rand::random_range(0..100) >= drop_chance(difficulty, cursed) + luck {
        return Ok(());
    }
    grant(
        tx,
        party_id,
        user_id,
        rarity_for(rand::random_range(0..100), difficulty),
    )
    .await?;
    Ok(())
}

/// Gives a random droppable item of a rarity; an item owned already pays its value in gold.
pub async fn grant(
    tx: &mut SqliteConnection,
    party_id: &str,
    user_id: &str,
    rarity: Rarity,
) -> AppResult<&'static str> {
    let pool: Vec<&Item> = CATALOG
        .iter()
        .filter(|i| i.rarity == rarity && i.price.is_none())
        .collect();
    let found = pool[rand::random_range(0..pool.len())];
    let now = time::now_str();
    let new = sqlx::query!(
        "INSERT OR IGNORE INTO inventory (user_id, item_key, obtained_at) VALUES (?, ?, ?)",
        user_id,
        found.key,
        now
    )
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !new {
        earn(tx, user_id, rarity.value()).await?;
    }
    if rarity != Common {
        activity::add(
            tx,
            party_id,
            Some(user_id),
            "item_found",
            None,
            json!({ "item_key": found.key, "rarity": rarity.as_str(), "duplicate": !new }),
        )
        .await?;
    }
    Ok(found.key)
}

/// `GET /items`: the catalogue, named in the language of `Accept-Language`.
pub async fn catalog(headers: HeaderMap) -> impl IntoResponse {
    let lang = i18n::negotiate(
        headers
            .get(axum::http::header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    );
    let items: Vec<Value> = CATALOG
        .iter()
        .map(|i| {
            json!({
                "key": i.key,
                "emoji": i.emoji,
                "rarity": i.rarity.as_str(),
                "price": i.price,
                "name": i18n::message(lang, &format!("item-{}", i.key.replace('_', "-"))),
                "description": i18n::message(lang, &format!("item-{}-desc", i.key.replace('_', "-"))),
            })
        })
        .collect();
    let consumables: Vec<Value> = crate::perks::CONSUMABLES
        .iter()
        .map(|(key, emoji, price)| {
            let id = format!("consumable-{}", key.replace('_', "-"));
            json!({
                "key": key,
                "emoji": emoji,
                "price": price,
                "name": i18n::message(lang, &id),
                "description": i18n::message(lang, &format!("{id}-desc")),
            })
        })
        .collect();
    axum::Json(json!({ "items": items, "consumables": consumables }))
}

/// `POST /me/items/{key}/buy`
pub async fn buy(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
) -> AppResult<impl IntoResponse> {
    let item = item(&key).ok_or_else(AppError::not_found)?;
    let price = item
        .price
        .ok_or_else(|| AppError::conflict("not_for_sale"))?;
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let now = time::now_str();
    let new = sqlx::query!(
        "INSERT OR IGNORE INTO inventory (user_id, item_key, obtained_at) VALUES (?, ?, ?)",
        user.id,
        item.key,
        now
    )
    .execute(&mut *tx)
    .await?
    .rows_affected()
        == 1;
    if !new {
        return Err(AppError::conflict("already_owned"));
    }
    let cost = crate::perks::price(&mut tx, &user, price).await?;
    spend(&mut tx, &user.id, cost).await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

#[derive(Deserialize)]
pub struct Showcase {
    displayed: bool,
}

/// `PATCH /me/items/{key}`: show an owned item in the profile (at most three).
pub async fn show(
    State(state): State<AppState>,
    user: AuthUser,
    Path(key): Path<String>,
    Json(req): Json<Showcase>,
) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    if req.displayed {
        let shown = sqlx::query_scalar!(
            r#"SELECT COUNT(*) AS "n!: i64" FROM inventory WHERE user_id = ? AND displayed = 1 AND item_key != ?"#,
            user.id,
            key
        )
        .fetch_one(&mut *tx)
        .await?;
        if shown >= 3 {
            return Err(AppError::conflict("showcase_full"));
        }
    }
    let done = sqlx::query!(
        "UPDATE inventory SET displayed = ? WHERE user_id = ? AND item_key = ?",
        req.displayed,
        user.id,
        key
    )
    .execute(&mut *tx)
    .await?
    .rows_affected();
    if done == 0 {
        return Err(AppError::not_found());
    }
    tx.commit().await?;
    Ok(axum::http::StatusCode::NO_CONTENT)
}

// ---------- pets ----------

#[derive(Deserialize)]
pub struct PetInput {
    species: String,
    name: String,
}

/// `PUT /me/pet`: adopts a pet, or renames it (and changes its species).
pub async fn adopt(
    State(state): State<AppState>,
    user: AuthUser,
    Json(req): Json<PetInput>,
) -> AppResult<impl IntoResponse> {
    if !game::PET_SPECIES.contains(&req.species.as_str()) {
        return Err(AppError::invalid("species", "unknown"));
    }
    let name = req.name.trim();
    if name.is_empty() || name.chars().count() > 30 {
        return Err(AppError::invalid("name", "invalid_length"));
    }
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let now = time::now_str();
    sqlx::query!(
        "INSERT INTO pets (user_id, species, name, adopted_at) VALUES (?1, ?2, ?3, ?4)
         ON CONFLICT (user_id) DO UPDATE SET species = ?2, name = ?3",
        user.id,
        req.species,
        name,
        now
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

/// `POST /me/pet/feed`: two more days of good mood, at most a week ahead.
pub async fn feed(State(state): State<AppState>, user: AuthUser) -> AppResult<impl IntoResponse> {
    let mut tx = state.db.begin_with("BEGIN IMMEDIATE").await?;
    let fed_until = sqlx::query_scalar!("SELECT fed_until FROM pets WHERE user_id = ?", user.id)
        .fetch_optional(&mut *tx)
        .await?
        .ok_or_else(AppError::not_found)?;
    let now = time::now();
    let from = fed_until
        .and_then(|f| f.parse::<jiff::Timestamp>().ok())
        .filter(|f| *f > now)
        .unwrap_or(now);
    let until = from + jiff::SignedDuration::from_hours(48);
    if until > now + jiff::SignedDuration::from_hours(24 * 7) {
        return Err(AppError::conflict("pet_full"));
    }
    let cost = crate::perks::price(&mut tx, &user, game::PET_FOOD_PRICE).await?;
    spend(&mut tx, &user.id, cost).await?;
    let until = time::fmt(until);
    sqlx::query!(
        "UPDATE pets SET fed_until = ? WHERE user_id = ?",
        until,
        user.id
    )
    .execute(&mut *tx)
    .await?;
    let me = me::load_me(&mut tx, &user.id).await?;
    tx.commit().await?;
    Ok(axum::Json(me))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn catalogue_is_consistent() {
        for rarity in [Common, Rare, Epic, Legendary] {
            assert!(
                CATALOG
                    .iter()
                    .any(|i| i.rarity == rarity && i.price.is_none()),
                "every rarity can drop"
            );
        }
        for (i, a) in CATALOG.iter().enumerate() {
            assert!(CATALOG[i + 1..].iter().all(|b| b.key != a.key));
            for lang in i18n::languages() {
                let id = format!("item-{}", a.key.replace('_', "-"));
                assert_ne!(i18n::message(&lang, &id), id, "{lang}: {id}");
                assert_ne!(
                    i18n::message(&lang, &format!("{id}-desc")),
                    format!("{id}-desc")
                );
            }
        }
        assert_eq!(rarity_for(99, Difficulty::Easy), Epic);
        assert_eq!(rarity_for(99, Difficulty::Epic), Legendary);
        assert_eq!(drop_chance(Difficulty::Epic, true), 40);
    }
}
