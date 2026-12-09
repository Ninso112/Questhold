// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Party play (ADR 0013): the weekly boss, streak shields, cursed quests and quest swaps.

mod boss;
mod curses;
mod shields;
mod swaps;

pub use boss::*;
pub use curses::*;
pub use shields::*;
pub use swaps::*;

use jiff::civil::Date;

/// ISO week of a date, e.g. `2026-W50`.
pub fn iso_week(date: Date) -> String {
    let w = date.iso_week_date();
    format!("{}-W{:02}", w.year(), w.week())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn iso_weeks() {
        assert_eq!(iso_week("2026-12-09".parse().unwrap()), "2026-W50");
        assert_eq!(iso_week("2027-01-01".parse().unwrap()), "2026-W53");
        assert_eq!(iso_week("2027-01-04".parse().unwrap()), "2027-W01");
    }
}
