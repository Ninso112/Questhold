// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The household around quests (ADR 0016): steps, proof photos, time windows, dependencies,
//! templates, the maintenance catalogue, rooms, the shopping list and rest days.

mod fields;
mod maintenance;
mod photos;
mod rest;
mod rooms;
mod shopping;
mod templates;
mod windows;

pub use fields::*;
pub use maintenance::*;
use photos::*;
pub use rest::*;
use rooms::*;
use shopping::*;
use templates::*;
pub use windows::*;

use axum::{
    Router,
    routing::{delete, get, put},
};

use crate::{
    AppState,
    error::{AppError, AppResult},
};

pub const MAX_STEPS: usize = 20;
const MAX_TITLE: usize = 120;
const MAX_PHOTO: usize = 1024 * 1024;
const MAX_TEMPLATES: i64 = 100;
const MAX_ROOMS: i64 = 30;
const MAX_SHOPPING: i64 = 200;
const MAX_REST_DAYS: i32 = 60;
/// `/party/…` routes of the household.
pub fn party_routes() -> Router<AppState> {
    Router::new()
        .route("/templates", get(list_templates).post(create_template))
        .route("/templates/{id}", delete(delete_template))
        .route("/rooms", get(list_rooms).post(create_room))
        .route("/rooms/{id}", put(update_room).delete(delete_room))
        .route("/shopping", get(list_shopping).post(add_shopping))
        .route("/shopping/checked", delete(clear_shopping))
        .route(
            "/shopping/{id}",
            put(check_shopping).delete(delete_shopping),
        )
}

/// `/quests/{quest_id}/…` routes of the household.
pub fn quest_routes() -> Router<AppState> {
    Router::new()
        .route("/{quest_id}/steps/{step_id}", put(check_step))
        .route(
            "/{quest_id}/photo",
            get(get_photo).put(put_photo).delete(delete_photo),
        )
}

pub fn me_routes() -> Router<AppState> {
    Router::new().route("/rest", put(set_rest).delete(end_rest))
}

fn text(field: &str, value: &str, max: usize) -> AppResult<String> {
    let value = value.trim();
    if value.is_empty() {
        return Err(AppError::invalid(field, "empty"));
    }
    if value.chars().count() > max {
        return Err(AppError::invalid(field, "too_long"));
    }
    Ok(value.to_owned())
}

pub fn validate_steps(steps: &[String]) -> AppResult<Vec<String>> {
    if steps.len() > MAX_STEPS {
        return Err(AppError::invalid("steps", "too_many"));
    }
    steps.iter().map(|s| text("steps", s, MAX_TITLE)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::i18n;
    use jiff::{Timestamp, tz::TimeZone};

    #[test]
    fn windows_span_midnight_and_weekdays() {
        let tz = TimeZone::UTC;
        // 2026-12-07 is a Monday.
        let at = |s: &str| s.parse::<Timestamp>().unwrap();
        let mondays = 1;
        assert!(in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-07T07:00:00Z")
        ));
        assert!(!in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-07T10:00:00Z")
        ));
        assert!(!in_window(
            "06:00",
            "10:00",
            mondays,
            &tz,
            at("2026-12-08T07:00:00Z")
        ));
        // Monday night until Tuesday 02:00 belongs to Monday.
        assert!(in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-07T23:00:00Z")
        ));
        assert!(in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-08T01:00:00Z")
        ));
        assert!(!in_window(
            "22:00",
            "02:00",
            mondays,
            &tz,
            at("2026-12-08T23:00:00Z")
        ));
    }

    #[test]
    fn rooms_grow_wild() {
        assert_eq!(
            [0, 3, 7, 14].map(room_state),
            ["tidy", "dusty", "overgrown", "wild"]
        );
    }

    #[test]
    fn maintenance_is_translated() {
        for m in MAINTENANCE {
            for lang in i18n::languages() {
                let id = format!("maintenance-{}", m.key.replace('_', "-"));
                assert_ne!(i18n::message(&lang, &id), id, "{lang} {id}");
                assert_ne!(
                    i18n::message(&lang, &format!("{id}-desc")),
                    format!("{id}-desc")
                );
            }
            assert!(
                crate::recurrence::Rule::parse(m.rrule).is_ok(),
                "{}",
                m.rrule
            );
        }
    }
}
