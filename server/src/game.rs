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

/// What a member keeps of a quest award of `xp` after `earned` quest XP today: the full rate up
/// to [`DAILY_FULL_XP`], [`OVER_CAP_PCT`] beyond it, at least 1 (audit B3).
pub fn soft_cap(earned: i64, xp: i64) -> i64 {
    let full = xp.min((DAILY_FULL_XP - earned).max(0));
    (full + (xp - full) * OVER_CAP_PCT / 100).max(xp.min(1))
}

/// XP for a helper the completer names: a share of the base award, at least 1 (audit B2).
pub fn helper_xp(base: i64) -> i64 {
    (base * HELPER_SHARE_PCT / 100).max(1)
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

// ---------- game values (docs/game-mechanics.md lists them; a test checks it) ----------

/// Quest XP a member earns at the full rate each (party-local) day.
pub const DAILY_FULL_XP: i64 = 600;
/// The rate beyond [`DAILY_FULL_XP`], in percent; gold follows XP.
pub const OVER_CAP_PCT: i64 = 25;
/// A named helper's share of the base XP, in percent; gold follows XP.
pub const HELPER_SHARE_PCT: i64 = 50;
/// Extra XP for a quest completed with a proof photo, in percent (at least 1).
pub const PHOTO_BONUS_PCT: i64 = 10;
/// A checked shopping item: XP, gold, and the XP cap per member and day.
pub const ERRAND_XP: i64 = 2;
pub const ERRAND_GOLD: i64 = 1;
pub const ERRAND_XP_PER_DAY: i64 = 20;
/// Days without anyone opening the app after which the scheduler leaves a party alone (no events,
/// no chronicles).
pub const ACTIVE_DAYS: i64 = 30;
/// Days of deeds that decide a hero's class.
pub const CLASS_DAYS: i64 = 60;

/// Highest completion bonus for XP and for gold, in percent.
pub const MAX_BONUS_PCT: i64 = 100;
/// Highest shop price cut, in percent.
pub const MAX_PRICE_CUT_PCT: i64 = 50;
/// Combo: XP percent per completion within the window, at most this many completions.
pub const COMBO_PCT: i64 = 5;
pub const MAX_COMBO: i64 = 5;
pub const COMBO_HOURS: i64 = 2;
/// Talents and their highest rank.
pub const TALENTS: [(&str, i64); 4] =
    [("diligence", 5), ("fortune", 5), ("luck", 3), ("thrift", 3)];
pub const TALENT_RESET_PRICE: i64 = 200;
/// Per talent rank: diligence XP %, fortune gold %, luck drop points, thrift price cut %.
pub const DILIGENCE_XP_PCT: i64 = 2;
pub const FORTUNE_GOLD_PCT: i64 = 4;
pub const LUCK_DROP: u32 = 3;
pub const THRIFT_CUT_PCT: i64 = 5;
/// Per building level: library XP %, tavern gold %.
pub const LIBRARY_XP_PCT: i64 = 2;
pub const TAVERN_GOLD_PCT: i64 = 3;
/// Per pet power: dog XP %, cat gold %, fox price cut %, owl drop points, dragon boss damage %,
/// turtle combo hours.
pub const DOG_XP_PCT: i64 = 5;
pub const CAT_GOLD_PCT: i64 = 5;
pub const FOX_CUT_PCT: i64 = 5;
pub const OWL_DROP: u32 = 3;
pub const DRAGON_BOSS_PCT: i64 = 10;
/// Consumables: key, emoji, base price.
pub const CONSUMABLES: [(&str, &str, i64); 3] = [
    ("xp_potion", "🧪", 80),
    ("gold_charm", "🪙", 60),
    ("lucky_clover", "🍀", 50),
];
pub const XP_POTION_PCT: i64 = 50;
pub const GOLD_CHARM_PCT: i64 = 50;
pub const CLOVER_DROP: u32 = 20;
/// Events: blessing XP %, golden hour gold %, meteor shower drop points, merchant price cut %.
pub const BLESSING_XP_PCT: i64 = 50;
pub const GOLDEN_HOUR_GOLD_PCT: i64 = 100;
pub const METEOR_DROP: u32 = 15;
pub const MERCHANT_CUT_PCT: i64 = 30;
/// Gold instead of a wheel shield when the member already holds the most.
pub const WHEEL_SHIELD_GOLD: i64 = 50;
/// One wheel item in this many is rare.
pub const WHEEL_RARE_ODDS: u32 = 4;

/// Wheel prize for a roll in 0..100.
pub fn wheel_prize(roll: u32) -> (&'static str, i64) {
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

/// Season tiers: name, XP per member, gold for every member.
pub const TIERS: [(&str, i64, i64); 3] = [
    ("bronze", 300, 50),
    ("silver", 1000, 150),
    ("gold", 2500, 400),
];
pub const CHAPTER_XP_PER_MEMBER: i64 = 400;
pub const CHAPTER_REWARD: i64 = 100;
pub const ORDER_REWARD: i64 = 60;
/// Buildings and their highest level.
pub const BUILDINGS: [(&str, i64); 3] = [("library", 5), ("tavern", 5), ("watchtower", 2)];
pub const BUILDING_COST: i64 = 500;
/// Rare events and how long they last, in minutes.
pub const EVENTS: [(&str, i64); 4] = [
    ("blessing", 120),
    ("golden_hour", 60),
    ("meteor_shower", 1440),
    ("wandering_merchant", 1440),
];
/// One chance in this many per party and scheduler minute: about every two days.
pub const EVENT_ODDS: u32 = 2880;
pub const MAX_STAKE: i64 = 500;
/// Gold a member may tip at once.
pub const MAX_TIP: i64 = 50;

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
        assert_eq!(helper_xp(40), 20);
        assert_eq!(helper_xp(1), 1);
        assert_eq!(soft_cap(0, 175), 175);
        assert_eq!(soft_cap(500, 175), 100 + 75 / 4);
        assert_eq!(soft_cap(900, 100), 25);
        assert_eq!(soft_cap(900, 2), 1);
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

    /// `docs/game-mechanics.md` states every value here; change both together.
    #[test]
    fn game_mechanics_doc_matches_the_values() {
        let doc = include_str!("../../docs/game-mechanics.md");
        let doc = doc.split_whitespace().collect::<Vec<_>>().join(" ");
        let joined = |items: &mut dyn Iterator<Item = String>| items.collect::<Vec<_>>().join(", ");
        let mut wheel: Vec<((&str, i64), u32)> = Vec::new();
        for roll in 0..100 {
            match wheel.last_mut() {
                Some((prize, n)) if *prize == wheel_prize(roll) => *n += 1,
                _ => wheel.push((wheel_prize(roll), 1)),
            }
        }
        let wheel = joined(&mut wheel.iter().map(|((kind, gold), pct)| match *kind {
            "gold" => format!("{gold} gold {pct} %"),
            _ => format!("{kind} {pct} %"),
        }));
        let [(bronze, bx, bg), (silver, sx, sg), (gold, gx, gg)] = TIERS;
        assert_eq!(
            DOG_XP_PCT, CAT_GOLD_PCT,
            "the page gives one value for both"
        );
        let expected = [
            format!("every helper they name gets {HELPER_SHARE_PCT} % of the base XP"),
            format!(
                "first {DAILY_FULL_XP} quest XP of a member's day pay in full, everything beyond \
                 pays {OVER_CAP_PCT} %"
            ),
            format!("A proof photo adds {PHOTO_BONUS_PCT} % XP"),
            format!(
                "A checked shopping item pays {ERRAND_XP} XP and {ERRAND_GOLD} gold, up to \
                 {ERRAND_XP_PER_DAY} XP per member and day"
            ),
            format!("| Streak shield (max. {MAX_SHIELDS} held) | {SHIELD_PRICE} |"),
            format!("| Pet food (2 days, max. 7) | {PET_FOOD_PRICE} |"),
            format!("| Talent reset | {TALENT_RESET_PRICE} |"),
            format!("| Building level n | {BUILDING_COST} × n,"),
            format!(
                "thrift talent (−{THRIFT_CUT_PCT} % per rank), a fox and the wandering merchant \
                 (−{MERCHANT_CUT_PCT} %), by at most {MAX_PRICE_CUT_PCT} %"
            ),
            format!("| {FREE_SHIELD_LEVEL} | frame `silver`, one free streak shield per week |"),
            format!("open and unclaimed {CURSE_DAYS} days past its due date"),
            format!("the deeds of the last {CLASS_DAYS} days"),
            format!(
                "at most +{MAX_BONUS_PCT} % XP and +{MAX_BONUS_PCT} % gold: combo +{COMBO_PCT} % XP \
                 per completion in the last {COMBO_HOURS} hours (max. {MAX_COMBO}), talents \
                 (diligence +{DILIGENCE_XP_PCT} % XP, fortune +{FORTUNE_GOLD_PCT} % gold per rank), \
                 library +{LIBRARY_XP_PCT} % XP and tavern +{TAVERN_GOLD_PCT} % gold per level, the \
                 pet (dog XP, cat gold +{CAT_GOLD_PCT} % per power), consumables (XP potion \
                 +{XP_POTION_PCT} % XP, gold charm +{GOLD_CHARM_PCT} % gold), events (blessing \
                 +{BLESSING_XP_PCT} % XP, golden hour +{GOLDEN_HOUR_GOLD_PCT} % gold)"
            ),
            format!(
                "luck talent {LUCK_DROP} points per rank, owl {OWL_DROP} per power, lucky clover \
                 {CLOVER_DROP}, meteor shower {METEOR_DROP}."
            ),
            format!("Dragon +{DRAGON_BOSS_PCT} % boss damage"),
            format!("fox −{FOX_CUT_PCT} % prices per power"),
            format!(
                "Ranks: {}.",
                joined(&mut TALENTS.iter().map(|(k, r)| format!("{k} {r}")))
            ),
            format!("**Wheel**: {wheel}."),
            format!(
                "pays {WHEEL_SHIELD_GOLD} gold instead; one wheel item in {WHEEL_RARE_ODDS} is rare"
            ),
            format!("{bronze} {bx} XP ({bg} gold each), {silver} {sx} ({sg}), {gold} {gx} ({gg})"),
            format!("{CHAPTER_XP_PER_MEMBER} XP per member, {CHAPTER_REWARD} gold each"),
            format!("{ORDER_REWARD} gold each"),
            format!(
                "library and tavern up to {}, watchtower up to {}",
                BUILDINGS[0].1, BUILDINGS[2].1
            ),
            format!("nobody has opened the app for {ACTIVE_DAYS} days"),
            format!("stake 0–{MAX_STAKE}"),
            format!("1–{MAX_TIP} per tip"),
        ];
        for phrase in expected {
            assert!(
                doc.contains(&phrase),
                "docs/game-mechanics.md lacks: {phrase}"
            );
        }
        assert_eq!(
            BUILDINGS[0].1, BUILDINGS[1].1,
            "library and tavern share one maximum"
        );
    }
}
