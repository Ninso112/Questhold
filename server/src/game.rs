// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Game rules: difficulties, XP ranges, the XP curve and level titles.
//! Documented in docs/game-mechanics.md; keep both in sync.

use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Difficulty {
    Trivial,
    Easy,
    Medium,
    Hard,
    Epic,
}

impl Difficulty {
    pub const ALL: [Difficulty; 5] = [
        Self::Trivial,
        Self::Easy,
        Self::Medium,
        Self::Hard,
        Self::Epic,
    ];

    pub fn as_str(self) -> &'static str {
        match self {
            Self::Trivial => "trivial",
            Self::Easy => "easy",
            Self::Medium => "medium",
            Self::Hard => "hard",
            Self::Epic => "epic",
        }
    }

    pub fn parse(s: &str) -> Option<Self> {
        Self::ALL.into_iter().find(|d| d.as_str() == s)
    }

    /// (min, max, default) XP for one completion.
    pub fn xp_range(self) -> (i64, i64, i64) {
        match self {
            Self::Trivial => (5, 15, 10),
            Self::Easy => (10, 30, 20),
            Self::Medium => (25, 60, 40),
            Self::Hard => (50, 120, 80),
            Self::Epic => (100, 250, 175),
        }
    }

    /// Clamps a proposed reward (e.g. from the AI) into the allowed range.
    pub fn clamp_xp(self, xp: i64) -> i64 {
        let (min, max, _) = self.xp_range();
        xp.clamp(min, max)
    }
}

/// Total XP needed to reach `level`: 100 * (level - 1)^1.5, rounded.
pub fn xp_for_level(level: u32) -> i64 {
    (100.0 * f64::from(level.saturating_sub(1)).powf(1.5)).round() as i64
}

pub fn level_for_xp(xp: i64) -> u32 {
    let mut level = 1;
    while xp >= xp_for_level(level + 1) {
        level += 1;
    }
    level
}

/// Title translation key for a level.
pub fn title_key(level: u32) -> &'static str {
    match level {
        0..=2 => "novice",
        3..=4 => "apprentice",
        5..=7 => "squire",
        8..=11 => "adventurer",
        12..=16 => "knight",
        17..=22 => "champion",
        23..=29 => "hero",
        30..=39 => "legend",
        _ => "mythic",
    }
}

/// Avatar frames, visible to the party: (key, level).
pub const FRAMES: [(&str, u32); 6] = [
    ("bronze", 5),
    ("silver", 10),
    ("gold", 15),
    ("emerald", 20),
    ("arcane", 30),
    ("mythic", 40),
];
/// App colour themes, applied by the app only: (key, level).
pub const THEMES: [(&str, u32); 5] = [
    ("ember", 3),
    ("forest", 8),
    ("ocean", 12),
    ("royal", 17),
    ("starlight", 23),
];
/// Party banners, by party level.
pub const BANNERS: [(&str, u32); 6] = [
    ("pennant", 2),
    ("shield", 5),
    ("tower", 10),
    ("dragon", 15),
    ("crown", 20),
    ("phoenix", 30),
];
pub const EPITHET_LEVEL: u32 = 5;
pub const QUEST_STYLE_LEVEL: u32 = 12;
pub const FREE_SHIELD_LEVEL: u32 = 10;
pub const SHIELD_PRICE: i64 = 150;
pub const MAX_SHIELDS: i64 = 3;
pub const PET_FOOD_PRICE: i64 = 30;
/// Days a quest may stay unclaimed before it is cursed.
pub const CURSE_DAYS: i64 = 3;

/// XP (and gold) for one award: 1.5 × the reward for cursed quests.
pub fn award_xp(xp_reward: i64, cursed: bool) -> i64 {
    if cursed {
        xp_reward + (xp_reward + 1) / 2
    } else {
        xp_reward
    }
}

/// Gold for one award: helpers get 10 % more, rounded up.
pub fn award_gold(xp: i64, helped: bool) -> i64 {
    if helped { xp + (xp + 9) / 10 } else { xp }
}

pub fn unlocked(table: &[(&str, u32)], key: &str, level: u32) -> bool {
    table.iter().any(|(k, l)| *k == key && *l <= level)
}

/// Party level from every XP the party's quests awarded.
pub fn party_level(party_xp: i64) -> u32 {
    level_for_xp(party_xp / 3)
}

pub fn party_title_key(level: u32) -> &'static str {
    match level {
        0..=2 => "camp",
        3..=5 => "hut",
        6..=9 => "cottage",
        10..=14 => "manor",
        15..=19 => "keep",
        20..=29 => "castle",
        _ => "citadel",
    }
}

/// Boss hit points: 80 % of the recent weekly XP, at least 150 per member.
pub fn boss_hp(members: i64, xp_last_four_weeks: i64) -> i64 {
    (150 * members.max(1)).max(xp_last_four_weeks * 8 / 40)
}

/// Gold per member for a defeated boss.
pub fn boss_reward(hp: i64, members: i64) -> i64 {
    (hp / (5 * members.max(1))).max(25)
}

/// Quest categories the AI picks from.
pub const CATEGORIES: [&str; 9] = [
    "kitchen",
    "cleaning",
    "laundry",
    "garden",
    "shopping",
    "repairs",
    "care",
    "paperwork",
    "other",
];

/// The class a category leads to.
pub fn class_for(category: &str) -> &'static str {
    match category {
        "kitchen" => "alchemist",
        "cleaning" => "paladin",
        "laundry" => "weaver",
        "garden" => "druid",
        "shopping" => "merchant",
        "repairs" => "artificer",
        "care" => "cleric",
        "paperwork" => "scribe",
        _ => "adventurer",
    }
}

/// A hero's class from the categories of their recent deeds.
pub fn class_of<'a>(categories: impl IntoIterator<Item = &'a str>) -> &'static str {
    let mut counts = std::collections::BTreeMap::<&str, usize>::new();
    let mut total = 0;
    for c in categories {
        total += 1;
        if c != "other" {
            *counts.entry(c).or_default() += 1;
        }
    }
    match counts.into_iter().max_by_key(|(_, n)| *n) {
        Some((c, n)) if n >= 5 && n * 5 >= total * 2 => class_for(c),
        _ => "adventurer",
    }
}

pub const PET_SPECIES: [&str; 6] = ["cat", "dog", "dragon", "owl", "fox", "turtle"];

pub fn pet_stage(owner_level: u32) -> &'static str {
    match owner_level {
        0..=4 => "baby",
        5..=14 => "young",
        15..=29 => "adult",
        _ => "legendary",
    }
}

const MOODS: [&str; 4] = ["neglected", "sad", "content", "happy"];

/// Mood from the days since the party's last completed quest; feeding makes it one step better.
pub fn pet_mood(idle_days: i64, fed: bool) -> &'static str {
    let base: usize = match idle_days {
        ..=1 => 3,
        2..=3 => 2,
        4..=6 => 1,
        _ => 0,
    };
    MOODS[(base + usize::from(fed)).min(3)]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn curve_values() {
        assert_eq!(xp_for_level(1), 0);
        assert_eq!(xp_for_level(2), 100);
        assert_eq!(xp_for_level(3), 283);
        assert_eq!(xp_for_level(10), 2700);
    }

    #[test]
    fn levels_from_xp() {
        assert_eq!(level_for_xp(0), 1);
        assert_eq!(level_for_xp(99), 1);
        assert_eq!(level_for_xp(100), 2);
        assert_eq!(level_for_xp(282), 2);
        assert_eq!(level_for_xp(283), 3);
        for level in 1..60 {
            assert_eq!(level_for_xp(xp_for_level(level)), level);
            assert!(xp_for_level(level + 1) > xp_for_level(level));
        }
    }

    #[test]
    fn clamping_and_ranges() {
        assert_eq!(Difficulty::Easy.clamp_xp(1000), 30);
        assert_eq!(Difficulty::Epic.clamp_xp(-5), 100);
        for d in Difficulty::ALL {
            let (min, max, default) = d.xp_range();
            assert!(min <= default && default <= max);
            assert_eq!(Difficulty::parse(d.as_str()), Some(d));
        }
    }

    #[test]
    fn rewards_and_unlocks() {
        assert_eq!(award_xp(40, true), 60);
        assert_eq!(award_xp(15, true), 23);
        assert_eq!(award_gold(40, true), 44);
        assert_eq!(award_gold(41, true), 46);
        assert!(unlocked(&FRAMES, "bronze", 5) && !unlocked(&FRAMES, "silver", 9));
        assert!(!unlocked(&FRAMES, "nope", 99));
        assert_eq!(boss_hp(2, 0), 300);
        assert_eq!(boss_hp(2, 4000), 800);
        assert_eq!(boss_reward(800, 2), 80);
        assert_eq!(boss_reward(100, 4), 25);
        assert_eq!(party_title_key(party_level(0)), "camp");
    }

    #[test]
    fn classes_and_pets() {
        let deeds = ["kitchen"; 5]
            .into_iter()
            .chain(["garden", "other", "other"]);
        assert_eq!(class_of(deeds), "alchemist");
        assert_eq!(class_of(["kitchen"; 4]), "adventurer");
        let mixed = ["kitchen"; 5].into_iter().chain(["other"; 8]);
        assert_eq!(class_of(mixed), "adventurer");
        assert_eq!(pet_stage(1), "baby");
        assert_eq!(pet_stage(30), "legendary");
        assert_eq!(pet_mood(0, false), "happy");
        assert_eq!(pet_mood(5, false), "sad");
        assert_eq!(pet_mood(5, true), "content");
        assert_eq!(pet_mood(30, false), "neglected");
        assert_eq!(pet_mood(0, true), "happy");
    }

    #[test]
    fn titles() {
        assert_eq!(title_key(1), "novice");
        assert_eq!(title_key(12), "knight");
        assert_eq!(title_key(99), "mythic");
    }
}
