// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The maintenance catalogue: suggested recurring chores.

use axum::{
    http::{HeaderMap, header},
    response::IntoResponse,
};
use serde_json::{Value, json};

use crate::i18n;

pub(super) struct Maintenance {
    pub(super) key: &'static str,
    pub(super) emoji: &'static str,
    pub(super) difficulty: &'static str,
    pub(super) rrule: &'static str,
}

pub(super) const MAINTENANCE: &[Maintenance] = &[
    Maintenance {
        key: "descale_kettle",
        emoji: "🫖",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "descale_coffee",
        emoji: "☕",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "washer_filter",
        emoji: "🧺",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=2",
    },
    Maintenance {
        key: "washer_hot_wash",
        emoji: "🌡️",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "dishwasher_filter",
        emoji: "🍽️",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY",
    },
    Maintenance {
        key: "fridge_defrost",
        emoji: "🧊",
        difficulty: "hard",
        rrule: "FREQ=MONTHLY;INTERVAL=6",
    },
    Maintenance {
        key: "hood_filter",
        emoji: "🍳",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "smoke_alarms",
        emoji: "🚨",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
    Maintenance {
        key: "vacuum_filter",
        emoji: "🧹",
        difficulty: "easy",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "drains",
        emoji: "🚿",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "radiators",
        emoji: "♨️",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
    Maintenance {
        key: "windows",
        emoji: "🪟",
        difficulty: "hard",
        rrule: "FREQ=MONTHLY;INTERVAL=3",
    },
    Maintenance {
        key: "mattress",
        emoji: "🛏️",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=6",
    },
    Maintenance {
        key: "plants_repot",
        emoji: "🪴",
        difficulty: "medium",
        rrule: "FREQ=MONTHLY;INTERVAL=12",
    },
];

pub async fn maintenance(headers: HeaderMap) -> impl IntoResponse {
    let lang = i18n::negotiate(
        headers
            .get(header::ACCEPT_LANGUAGE)
            .and_then(|v| v.to_str().ok()),
    );
    let items: Vec<Value> = MAINTENANCE
        .iter()
        .map(|m| {
            let id = format!("maintenance-{}", m.key.replace('_', "-"));
            json!({
                "key": m.key, "emoji": m.emoji, "difficulty": m.difficulty, "rrule": m.rrule,
                "title": i18n::message(lang, &id),
                "description": i18n::message(lang, &format!("{id}-desc")),
            })
        })
        .collect();
    axum::Json(json!({ "items": items }))
}
