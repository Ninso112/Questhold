// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Repetition rules: a subset of RFC 5545 RRULE on local dates.
//!
//! Supported: `FREQ=DAILY|WEEKLY|MONTHLY`, `INTERVAL=1..=365`, `BYDAY=MO,TU,…` (weekly only).
//! Weeks start on Monday. A monthly rule on the 29th to 31st falls on the last day of shorter
//! months (RFC 5545 would skip those months; for chores that is never what people mean).
//! Times of day and DST are handled when a date becomes a due instant (`time::due_at`).

use jiff::civil::{Date, Weekday};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Freq {
    Daily,
    Weekly,
    Monthly,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Rule {
    pub freq: Freq,
    pub interval: i64,
    /// Weekly only; empty means the weekday of the first occurrence.
    pub by_day: Vec<Weekday>,
}

const DAYS: [(&str, Weekday); 7] = [
    ("MO", Weekday::Monday),
    ("TU", Weekday::Tuesday),
    ("WE", Weekday::Wednesday),
    ("TH", Weekday::Thursday),
    ("FR", Weekday::Friday),
    ("SA", Weekday::Saturday),
    ("SU", Weekday::Sunday),
];

impl Rule {
    /// Parses an RRULE (with or without the `RRULE:` prefix); `Err` names the problem.
    pub fn parse(text: &str) -> Result<Self, &'static str> {
        let text = text.trim();
        let text = text.strip_prefix("RRULE:").unwrap_or(text);
        let (mut freq, mut interval, mut by_day) = (None, 1, vec![]);
        for part in text.split(';').filter(|p| !p.is_empty()) {
            let (key, value) = part.split_once('=').ok_or("syntax")?;
            match key.to_ascii_uppercase().as_str() {
                "FREQ" => {
                    freq = Some(match value.to_ascii_uppercase().as_str() {
                        "DAILY" => Freq::Daily,
                        "WEEKLY" => Freq::Weekly,
                        "MONTHLY" => Freq::Monthly,
                        _ => return Err("unsupported_freq"),
                    });
                }
                "INTERVAL" => {
                    interval = value.parse().map_err(|_| "invalid_interval")?;
                    if !(1..=365).contains(&interval) {
                        return Err("invalid_interval");
                    }
                }
                "BYDAY" => {
                    for day in value.split(',') {
                        let day = day.trim().to_ascii_uppercase();
                        let (_, wd) = DAYS
                            .iter()
                            .find(|(n, _)| *n == day)
                            .ok_or("invalid_byday")?;
                        if !by_day.contains(wd) {
                            by_day.push(*wd);
                        }
                    }
                }
                "WKST" if value.eq_ignore_ascii_case("MO") => {}
                _ => return Err("unsupported_part"),
            }
        }
        let freq = freq.ok_or("missing_freq")?;
        if freq != Freq::Weekly && !by_day.is_empty() {
            return Err("byday_needs_weekly");
        }
        by_day.sort_by_key(|d| d.to_monday_zero_offset());
        Ok(Self {
            freq,
            interval,
            by_day,
        })
    }

    /// Canonical text, e.g. `FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH`.
    pub fn to_rrule(&self) -> String {
        let freq = match self.freq {
            Freq::Daily => "DAILY",
            Freq::Weekly => "WEEKLY",
            Freq::Monthly => "MONTHLY",
        };
        let mut text = format!("FREQ={freq};INTERVAL={}", self.interval);
        if !self.by_day.is_empty() {
            let days: Vec<_> = self
                .by_day
                .iter()
                .map(|d| DAYS.iter().find(|(_, w)| w == d).expect("weekday").0)
                .collect();
            text += &format!(";BYDAY={}", days.join(","));
        }
        text
    }

    /// The first occurrence strictly after `after`, for a series starting at `start`.
    pub fn next_after(&self, start: Date, after: Date) -> Date {
        if after < start {
            return self.first(start);
        }
        match self.freq {
            Freq::Daily => {
                let step = (days_between(start, after) / self.interval + 1) * self.interval;
                add_days(start, step)
            }
            Freq::Weekly => {
                let days = if self.by_day.is_empty() {
                    vec![start.weekday()]
                } else {
                    self.by_day.clone()
                };
                let start_week = week_number(start);
                // Within interval+1 weeks there is always a match.
                (1..=7 * (self.interval + 1))
                    .map(|n| add_days(after, n))
                    .find(|d| {
                        days.contains(&d.weekday())
                            && (week_number(*d) - start_week) % self.interval == 0
                    })
                    .expect("weekly rule always matches")
            }
            Freq::Monthly => {
                let months = (after.year() as i64 - start.year() as i64) * 12
                    + (after.month() as i64 - start.month() as i64);
                let mut k = months.div_euclid(self.interval) * self.interval;
                loop {
                    let candidate = month_day(start, k);
                    if candidate > after {
                        return candidate;
                    }
                    k += self.interval;
                }
            }
        }
    }

    /// The first occurrence on or after `start` (a weekly rule may not match `start` itself).
    pub fn first(&self, start: Date) -> Date {
        match self.freq {
            Freq::Weekly if !self.by_day.is_empty() && !self.by_day.contains(&start.weekday()) => {
                self.next_after(start, start)
            }
            _ => start,
        }
    }

    /// The latest occurrence on or before `on`, if any after `after`. Used to catch up on missed
    /// occurrences without creating each one.
    pub fn latest_until(&self, start: Date, after: Date, on: Date) -> Option<Date> {
        let mut latest = None;
        let mut date = self.next_after(start, after);
        while date <= on {
            latest = Some(date);
            date = self.next_after(start, date);
        }
        latest
    }
}

fn add_days(date: Date, days: i64) -> Date {
    date.checked_add(jiff::Span::new().days(days))
        .expect("date in range")
}

fn days_between(from: Date, to: Date) -> i64 {
    to.duration_since(from).as_secs() / 86_400
}

/// Number of the Monday-based week since a fixed epoch.
fn week_number(date: Date) -> i64 {
    let monday = add_days(date, -i64::from(date.weekday().to_monday_zero_offset()));
    days_between(jiff::civil::date(2000, 1, 3), monday).div_euclid(7)
}

/// `start`'s day of month, `months` months later, clamped to the month's last day.
fn month_day(start: Date, months: i64) -> Date {
    let total = start.year() as i64 * 12 + (start.month() as i64 - 1) + months;
    let (year, month) = (
        total.div_euclid(12) as i16,
        (total.rem_euclid(12) + 1) as i8,
    );
    let first = jiff::civil::date(year, month, 1);
    jiff::civil::date(year, month, start.day().min(first.days_in_month()))
}

#[cfg(test)]
mod tests {
    use jiff::civil::date;

    use super::*;

    fn rule(text: &str) -> Rule {
        Rule::parse(text).unwrap()
    }

    #[test]
    fn parsing_and_canonical_form() {
        assert_eq!(
            rule("RRULE:freq=weekly;byday=th,mo,MO").to_rrule(),
            "FREQ=WEEKLY;INTERVAL=1;BYDAY=MO,TH"
        );
        assert_eq!(
            rule("FREQ=DAILY;INTERVAL=3").to_rrule(),
            "FREQ=DAILY;INTERVAL=3"
        );
        assert_eq!(Rule::parse("FREQ=YEARLY"), Err("unsupported_freq"));
        assert_eq!(Rule::parse("FREQ=DAILY;COUNT=3"), Err("unsupported_part"));
        assert_eq!(
            Rule::parse("FREQ=DAILY;BYDAY=MO"),
            Err("byday_needs_weekly")
        );
        assert_eq!(
            Rule::parse("FREQ=DAILY;INTERVAL=0"),
            Err("invalid_interval")
        );
        assert_eq!(Rule::parse("INTERVAL=2"), Err("missing_freq"));
        assert_eq!(Rule::parse("FREQ=WEEKLY;BYDAY=XX"), Err("invalid_byday"));
    }

    #[test]
    fn daily_every_n_days() {
        let r = rule("FREQ=DAILY;INTERVAL=3");
        let start = date(2026, 3, 1);
        assert_eq!(r.next_after(start, start), date(2026, 3, 4));
        assert_eq!(r.next_after(start, date(2026, 3, 5)), date(2026, 3, 7));
        assert_eq!(r.next_after(start, date(2026, 2, 1)), start);
        // Across the DST change in Europe (29 March 2026) dates simply continue.
        assert_eq!(r.next_after(start, date(2026, 3, 28)), date(2026, 3, 31));
    }

    #[test]
    fn weekly_with_days_and_interval() {
        let r = rule("FREQ=WEEKLY;BYDAY=MO,TH");
        let start = date(2026, 12, 7); // Monday
        assert_eq!(r.next_after(start, start), date(2026, 12, 10));
        assert_eq!(r.next_after(start, date(2026, 12, 10)), date(2026, 12, 14));
        let every_other = rule("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH");
        assert_eq!(
            every_other.next_after(start, date(2026, 12, 10)),
            date(2026, 12, 21)
        );
        // Over the new year: week numbering does not restart.
        assert_eq!(
            every_other.next_after(start, date(2026, 12, 31)),
            date(2027, 1, 4)
        );
        // Without BYDAY the start's weekday repeats; a start not on a listed day moves forward.
        assert_eq!(
            rule("FREQ=WEEKLY").next_after(start, start),
            date(2026, 12, 14)
        );
        assert_eq!(
            rule("FREQ=WEEKLY;BYDAY=FR").first(start),
            date(2026, 12, 11)
        );
    }

    #[test]
    fn monthly_clamps_to_month_end() {
        let r = rule("FREQ=MONTHLY");
        let start = date(2026, 1, 31);
        assert_eq!(r.next_after(start, start), date(2026, 2, 28));
        assert_eq!(r.next_after(start, date(2026, 2, 28)), date(2026, 3, 31));
        assert_eq!(r.next_after(start, date(2026, 4, 1)), date(2026, 4, 30));
        assert_eq!(
            r.next_after(date(2028, 1, 30), date(2028, 1, 30)),
            date(2028, 2, 29)
        );
        let quarterly = rule("FREQ=MONTHLY;INTERVAL=3");
        assert_eq!(
            quarterly.next_after(start, date(2026, 2, 1)),
            date(2026, 4, 30)
        );
        assert_eq!(
            quarterly.next_after(date(2026, 11, 15), date(2026, 11, 15)),
            date(2027, 2, 15)
        );
    }

    #[test]
    fn catching_up_on_missed_occurrences() {
        let r = rule("FREQ=DAILY");
        let start = date(2026, 6, 1);
        assert_eq!(
            r.latest_until(start, date(2026, 6, 2), date(2026, 6, 9)),
            Some(date(2026, 6, 9))
        );
        assert_eq!(
            r.latest_until(start, date(2026, 6, 9), date(2026, 6, 9)),
            None
        );
        let weekly = rule("FREQ=WEEKLY;BYDAY=SA");
        assert_eq!(
            weekly.latest_until(date(2026, 6, 6), date(2026, 6, 6), date(2026, 6, 25)),
            Some(date(2026, 6, 20))
        );
    }
}
