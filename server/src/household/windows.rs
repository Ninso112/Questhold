// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Time windows: when a quest may be completed.

use jiff::{Timestamp, civil::Date, tz::TimeZone};
use serde::Deserialize;
use serde_json::{Value, json};

use crate::{
    error::{AppError, AppResult},
    time,
};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WindowInput {
    start: String,
    end: String,
    days: Vec<u8>,
}

/// (start, end, weekday bits) of a valid window.
pub fn parse_window(w: &WindowInput) -> AppResult<(String, String, i64)> {
    if !time::valid_time(&w.start) || !time::valid_time(&w.end) || w.start == w.end {
        return Err(AppError::invalid("window", "invalid"));
    }
    if w.days.is_empty() || w.days.iter().any(|d| !(1..=7).contains(d)) {
        return Err(AppError::invalid("window", "invalid_days"));
    }
    let bits = w.days.iter().fold(0, |b, d| b | (1 << (d - 1)));
    Ok((w.start.clone(), w.end.clone(), bits))
}

pub(super) fn window_json(start: Option<&str>, end: Option<&str>, days: Option<i64>) -> Value {
    match (start, end, days) {
        (Some(s), Some(e), Some(d)) => {
            let days: Vec<i64> = (1..=7).filter(|i| d & (1 << (i - 1)) != 0).collect();
            json!({ "start": s, "end": e, "days": days })
        }
        _ => Value::Null,
    }
}

/// Whether `now` lies in the window (party time zone); `end` before `start` spans midnight and
/// belongs to the day it started on.
pub(super) fn in_window(start: &str, end: &str, days: i64, tz: &TimeZone, now: Timestamp) -> bool {
    let local = now.to_zoned_datetime(tz.clone());
    let hm = local.strftime("%H:%M").to_string();
    let weekday = |date: Date| i64::from(date.weekday().to_monday_one_offset());
    let on = |date: Date| days & (1 << (weekday(date) - 1)) != 0;
    if start < end {
        on(local.date()) && start <= hm.as_str() && hm.as_str() < end
    } else if hm.as_str() >= start {
        on(local.date())
    } else {
        hm.as_str() < end && local.date().yesterday().is_ok_and(on)
    }
}
