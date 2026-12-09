// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Time helpers. All instants are stored as UTC text in one fixed format so they sort correctly.

use jiff::{SignedDuration, Timestamp, civil, tz::TimeZone};

const FORMAT: &str = "%Y-%m-%dT%H:%M:%SZ";

pub fn now() -> Timestamp {
    Timestamp::now()
}

pub fn fmt(ts: Timestamp) -> String {
    ts.strftime(FORMAT).to_string()
}

pub fn now_str() -> String {
    fmt(now())
}

pub fn in_from_now(d: SignedDuration) -> String {
    fmt(now().checked_add(d).expect("timestamp overflow"))
}

/// True if the stored instant lies in the past.
pub fn is_past(stored: &str) -> bool {
    stored.parse::<Timestamp>().map_or(true, |ts| ts <= now())
}

pub fn valid_time_zone(name: &str) -> bool {
    TimeZone::get(name).is_ok()
}

/// Instant of a local due date (and optional HH:MM) in a time zone; end of day without a time.
pub fn due_at(date: &str, time: Option<&str>, tz_name: &str) -> Option<String> {
    let date: civil::Date = date.parse().ok()?;
    let time: civil::Time = match time {
        Some(t) => format!("{t}:00").parse().ok()?,
        None => civil::time(23, 59, 0, 0),
    };
    let tz = TimeZone::get(tz_name).ok()?;
    let zoned = date.to_datetime(time).to_zoned_datetime(tz).ok()?;
    Some(fmt(zoned.timestamp()))
}

pub fn valid_date(s: &str) -> bool {
    s.len() == 10 && s.parse::<civil::Date>().is_ok()
}

pub fn valid_time(s: &str) -> bool {
    s.len() == 5 && format!("{s}:00").parse::<civil::Time>().is_ok()
}

/// UTC bounds of a local day; DST days are 23 or 25 hours long.
pub fn day_bounds(date: civil::Date, tz: &TimeZone) -> Option<(String, String)> {
    let start = date.to_zoned_datetime(tz.clone()).ok()?;
    let end = date.tomorrow().ok()?.to_zoned_datetime(tz.clone()).ok()?;
    Some((fmt(start.timestamp()), fmt(end.timestamp())))
}

/// The local day of a stored instant.
pub fn local_day(stored: &str, tz: &TimeZone) -> Option<civil::Date> {
    let ts: Timestamp = stored.parse().ok()?;
    Some(ts.to_zoned_datetime(tz.clone()).date())
}

/// The UTC instant a local day starts, as stored.
pub fn day_start(day: civil::Date, tz: &TimeZone) -> String {
    fmt(day
        .to_zoned_datetime(tz.clone())
        .map_or(Timestamp::UNIX_EPOCH, |z| z.timestamp()))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn due_at_respects_time_zone_and_dst() {
        // Berlin is UTC+1 in winter, UTC+2 in summer.
        assert_eq!(
            due_at("2026-01-15", Some("08:30"), "Europe/Berlin").unwrap(),
            "2026-01-15T07:30:00Z"
        );
        assert_eq!(
            due_at("2026-07-15", Some("08:30"), "Europe/Berlin").unwrap(),
            "2026-07-15T06:30:00Z"
        );
        assert_eq!(
            due_at("2026-07-15", None, "Europe/Berlin").unwrap(),
            "2026-07-15T21:59:00Z"
        );
        assert!(due_at("2026-02-30", None, "Europe/Berlin").is_none());
        assert!(due_at("2026-02-03", None, "Mars/Olympus").is_none());
    }

    #[test]
    fn validators() {
        assert!(valid_date("2026-12-08"));
        assert!(!valid_date("2026-12-8"));
        assert!(valid_time("23:59"));
        assert!(!valid_time("24:00"));
        assert!(!valid_time("7:00"));
        assert!(valid_time_zone("Europe/Berlin"));
    }
}
