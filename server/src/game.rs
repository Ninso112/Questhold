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
    fn titles() {
        assert_eq!(title_key(1), "novice");
        assert_eq!(title_key(12), "knight");
        assert_eq!(title_key(99), "mythic");
    }
}
