// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Optional game systems a party can turn off (ADR 0019). The core (quests, stories, XP, levels,
//! streaks, the feed) is always on.

use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use sqlx::SqliteConnection;

use crate::error::{AppError, AppResult};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Feature {
    Gold,
    Boss,
    Curses,
    Swaps,
    Drops,
    Pets,
    Perks,
    Duels,
    Adventure,
    Rooms,
    Shopping,
    Achievements,
    Portraits,
    Chronicle,
}

impl Feature {
    pub const ALL: [Feature; 14] = [
        Feature::Gold,
        Feature::Boss,
        Feature::Curses,
        Feature::Swaps,
        Feature::Drops,
        Feature::Pets,
        Feature::Perks,
        Feature::Duels,
        Feature::Adventure,
        Feature::Rooms,
        Feature::Shopping,
        Feature::Achievements,
        Feature::Portraits,
        Feature::Chronicle,
    ];

    pub fn key(self) -> &'static str {
        match self {
            Feature::Gold => "gold",
            Feature::Boss => "boss",
            Feature::Curses => "curses",
            Feature::Swaps => "swaps",
            Feature::Drops => "drops",
            Feature::Pets => "pets",
            Feature::Perks => "perks",
            Feature::Duels => "duels",
            Feature::Adventure => "adventure",
            Feature::Rooms => "rooms",
            Feature::Shopping => "shopping",
            Feature::Achievements => "achievements",
            Feature::Portraits => "portraits",
            Feature::Chronicle => "chronicle",
        }
    }

    pub fn parse(key: &str) -> Option<Feature> {
        Feature::ALL.into_iter().find(|f| f.key() == key)
    }

    /// The systems this one cannot work without.
    pub fn needs(self) -> &'static [Feature] {
        match self {
            Feature::Drops
            | Feature::Pets
            | Feature::Perks
            | Feature::Duels
            | Feature::Adventure => &[Feature::Gold],
            _ => &[],
        }
    }

    fn bit(self) -> u32 {
        1 << (self as u32)
    }
}

/// The systems that are on in a party.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Features(u32);

impl Default for Features {
    fn default() -> Self {
        Features::all()
    }
}

impl Features {
    pub fn all() -> Self {
        Features(Feature::ALL.iter().fold(0, |bits, f| bits | f.bit()))
    }

    pub fn none() -> Self {
        Features(0)
    }

    /// The systems a new party starts with: `simple`, `standard` or `all`.
    pub fn profile(name: &str) -> Option<Self> {
        match name {
            "simple" => Some(Features::none()),
            "standard" => Some(Features::from_iter([
                Feature::Gold,
                Feature::Boss,
                Feature::Achievements,
                Feature::Chronicle,
            ])),
            "all" => Some(Features::all()),
            _ => None,
        }
    }

    pub fn on(self, feature: Feature) -> bool {
        self.0 & feature.bit() != 0
    }

    /// Turns `feature` on or off, with what it needs (on) or what needs it (off).
    pub fn set(&mut self, feature: Feature, on: bool) {
        if on {
            self.0 |= feature.bit();
            for need in feature.needs() {
                self.set(*need, true);
            }
        } else {
            self.0 &= !feature.bit();
            for other in Feature::ALL {
                if other.needs().contains(&feature) {
                    self.set(other, false);
                }
            }
        }
    }

    /// Fails with `feature_disabled` if `feature` is off.
    pub fn require(self, feature: Feature) -> AppResult<()> {
        if self.on(feature) {
            Ok(())
        } else {
            Err(disabled(feature))
        }
    }

    /// `{ "gold": true, … }` with every system.
    pub fn json(self) -> Value {
        Value::Object(
            Feature::ALL
                .into_iter()
                .map(|f| (f.key().to_owned(), Value::Bool(self.on(f))))
                .collect::<Map<_, _>>(),
        )
    }

    /// Builds the set from a comma-separated list of systems that are off.
    pub fn from_off_list(off: Option<&str>) -> Self {
        let mut features = Features::all();
        for key in off.unwrap_or_default().split(',') {
            if let Some(f) = Feature::parse(key) {
                features.0 &= !f.bit();
            }
        }
        features
    }
}

impl FromIterator<Feature> for Features {
    fn from_iter<I: IntoIterator<Item = Feature>>(iter: I) -> Self {
        Features(iter.into_iter().fold(0, |bits, f| bits | f.bit()))
    }
}

pub fn disabled(feature: Feature) -> AppError {
    AppError::forbidden_because("feature_disabled")
        .with_details(serde_json::json!({ "feature": feature.key() }))
}

/// The systems that are on in `party_id`.
pub async fn load(db: &mut SqliteConnection, party_id: &str) -> AppResult<Features> {
    let off = sqlx::query_scalar!(
        "SELECT group_concat(feature) FROM party_features_off WHERE party_id = ?",
        party_id
    )
    .fetch_one(db)
    .await?;
    Ok(Features::from_off_list(off.as_deref()))
}

/// Whether `feature` is on in `party_id`.
pub async fn on(db: &mut SqliteConnection, party_id: &str, feature: Feature) -> AppResult<bool> {
    Ok(load(db, party_id).await?.on(feature))
}

/// Stores `features` as the party's systems.
pub async fn save(db: &mut SqliteConnection, party_id: &str, features: Features) -> AppResult<()> {
    sqlx::query!(
        "DELETE FROM party_features_off WHERE party_id = ?",
        party_id
    )
    .execute(&mut *db)
    .await?;
    for f in Feature::ALL.into_iter().filter(|f| !features.on(*f)) {
        let key = f.key();
        sqlx::query!(
            "INSERT INTO party_features_off (party_id, feature) VALUES (?, ?)",
            party_id,
            key
        )
        .execute(&mut *db)
        .await?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn keys_round_trip() {
        for f in Feature::ALL {
            assert_eq!(Feature::parse(f.key()), Some(f));
            assert_eq!(serde_json::to_value(f).unwrap(), f.key());
        }
    }

    #[test]
    fn dependencies_follow_on_write() {
        let mut f = Features::none();
        f.set(Feature::Duels, true);
        assert!(f.on(Feature::Duels) && f.on(Feature::Gold));
        f.set(Feature::Pets, true);
        f.set(Feature::Gold, false);
        assert!(!f.on(Feature::Duels) && !f.on(Feature::Pets) && !f.on(Feature::Gold));
        f.set(Feature::Gold, true);
        assert!(!f.on(Feature::Duels), "dependants stay off");
    }

    #[test]
    fn profiles_are_consistent() {
        for name in ["simple", "standard", "all"] {
            let p = Features::profile(name).unwrap();
            for f in Feature::ALL.into_iter().filter(|f| p.on(*f)) {
                assert!(f.needs().iter().all(|n| p.on(*n)), "{name}: {f:?}");
            }
        }
        assert!(Features::profile("plain").is_none());
        let standard = Features::profile("standard").unwrap();
        assert!(standard.on(Feature::Boss) && !standard.on(Feature::Swaps));
    }

    #[test]
    fn off_lists_parse() {
        let f = Features::from_off_list(Some("boss,gold,unknown"));
        assert!(!f.on(Feature::Boss) && !f.on(Feature::Gold) && f.on(Feature::Swaps));
        assert_eq!(Features::from_off_list(None), Features::all());
    }
}
