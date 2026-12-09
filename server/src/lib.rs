// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Questhold server: HTTP API for the household quest RPG.

pub mod activity;
pub mod adventure;
pub mod ai;
pub mod auth;
pub mod avatar;
pub mod award;
pub mod backup;
pub mod chronicle;
pub mod cleanup;
pub mod clients;
pub mod config;
pub mod error;
pub mod features;
pub mod game;
pub mod hero;
pub mod household;
pub mod i18n;
pub mod items;
pub mod me;
pub mod paging;
pub mod party;
pub mod perks;
pub mod play;
pub mod push;
pub mod quests;
pub mod ratelimit;
pub mod recurrence;
pub mod rewards;
pub mod series;
pub mod social;
pub mod story;
pub mod style;
pub mod time;
pub mod upload;

use std::{str::FromStr, sync::Arc, time::Duration};

use axum::{Router, extract::State, middleware, response::IntoResponse, routing::get};
use serde_json::{Value, json};
use sqlx::{
    SqlitePool,
    sqlite::{SqliteConnectOptions, SqliteJournalMode, SqlitePoolOptions},
};

use crate::{
    config::Config,
    error::{AppError, AppResult},
    game::Difficulty,
    ratelimit::RateLimiter,
    style::Styles,
};

/// API version reported by `/api/v1/meta`.
pub const API_VERSION: &str = "1";

#[derive(Clone)]
pub struct AppState {
    pub db: SqlitePool,
    pub config: Arc<Config>,
    pub limiter: Arc<RateLimiter>,
    pub ai: Arc<ai::Ai>,
    pub styles: Arc<Styles>,
    /// None when push is not configured: apps then poll.
    pub push: Option<Arc<dyn push::PushSender>>,
    /// Keys of background jobs in progress (e.g. a hero description), so they run once.
    pub busy: Arc<std::sync::Mutex<std::collections::HashSet<String>>>,
    /// Random item drops on completion; tests turn them off to stay deterministic.
    pub item_drops: bool,
}

impl AppState {
    /// Marks `key` busy; false if it already was. Pair with [`AppState::done`].
    pub fn start(&self, key: &str) -> bool {
        self.busy.lock().expect("lock").insert(key.to_owned())
    }

    pub fn done(&self, key: &str) {
        self.busy.lock().expect("lock").remove(key);
    }
}

impl AppState {
    /// Fails if a narrative style preset or the default style is invalid.
    pub fn new(db: SqlitePool, config: Config) -> Result<Self, String> {
        Ok(Self {
            db,
            ai: Arc::new(ai::Ai::new(config.ai.clone())),
            styles: Arc::new(Styles::load(&config.style)?),
            push: match &config.fcm_credentials {
                Some(json) => Some(Arc::new(push::fcm::Fcm::new(json)?)),
                None => None,
            },
            config: Arc::new(config),
            limiter: Arc::default(),
            busy: Arc::default(),
            item_drops: true,
        })
    }
}

/// Background jobs, once a minute: moves overdue recurring quests, writes due chronicles and
/// weekly reviews, curses neglected quests, spends streak shields, backs up and cleans up.
pub fn spawn_scheduler(state: AppState) {
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(60));
        loop {
            tick.tick().await;
            let now = jiff::Timestamp::now();
            if let Err(e) = series::roll_forward(&state, now).await {
                tracing::error!(error = ?e, "moving recurring quests failed");
            }
            if let Err(e) = chronicle::run_due(&state, now).await {
                tracing::error!(error = ?e, "nightly chronicles failed");
            }
            if let Err(e) = play::curse_due(&state, now).await {
                tracing::error!(error = ?e, "cursing quests failed");
            }
            if let Err(e) = play::guard_streaks(&state, now).await {
                tracing::error!(error = ?e, "streak shields failed");
            }
            if let Err(e) = adventure::run_events(&state, now).await {
                tracing::error!(error = ?e, "rare events failed");
            }
            if let Err(e) = adventure::settle_duels(&state, now).await {
                tracing::error!(error = ?e, "settling duels failed");
            }
            if let Err(e) = backup::run_due(&state, now).await {
                tracing::error!(error = ?e, "daily backup failed");
            }
            if let Err(e) = cleanup::run_due(&state, now).await {
                tracing::error!(error = ?e, "daily cleanup failed");
            }
        }
    });
}

pub fn new_id() -> String {
    uuid::Uuid::now_v7().to_string()
}

/// Opens (and creates) the database and runs pending migrations.
pub async fn connect(url: &str) -> Result<SqlitePool, sqlx::Error> {
    let options = SqliteConnectOptions::from_str(url)?
        .create_if_missing(true)
        .journal_mode(SqliteJournalMode::Wal)
        .busy_timeout(Duration::from_secs(10))
        .foreign_keys(true);
    let pool = SqlitePoolOptions::new().connect_with(options).await?;
    sqlx::migrate!().run(&pool).await?;
    Ok(pool)
}

/// Builds the application router.
pub fn app(state: AppState) -> Router {
    let api = Router::new()
        .route("/meta", get(meta))
        .route("/styles", get(style::list_presets))
        .route("/items", get(items::catalog))
        .route("/maintenance", get(household::maintenance))
        .route("/users/{user_id}/avatar", get(avatar::get))
        .nest("/auth", auth::routes())
        .nest(
            "/me",
            me::routes()
                .merge(household::me_routes())
                .merge(perks::routes())
                .merge(clients::me_routes()),
        )
        .nest(
            "/party",
            party::routes()
                .merge(household::party_routes())
                .merge(adventure::routes())
                .merge(social::party_routes())
                .merge(clients::party_routes()),
        )
        .nest("/quests", quests::routes().merge(household::quest_routes()))
        .nest("/feed", quests::feed_routes().merge(social::feed_routes()))
        .nest("/devices", push::routes())
        .nest("/admin", backup::routes());
    Router::new()
        .route("/healthz", get(healthz))
        .nest("/api/v1", api)
        .merge(clients::public_routes())
        .fallback(|| async { AppError::not_found() })
        .layer(middleware::from_fn(error::localize))
        .with_state(state)
}

async fn healthz() -> &'static str {
    "ok"
}

async fn meta(State(state): State<AppState>) -> AppResult<impl IntoResponse> {
    let users = sqlx::query_scalar!(r#"SELECT COUNT(*) AS "n!: i64" FROM users"#)
        .fetch_one(&state.db)
        .await?;
    let difficulties: Vec<_> = Difficulty::ALL
        .into_iter()
        .map(|d| {
            let (min, max, default) = d.xp_range();
            json!({ "difficulty": d, "xp_min": min, "xp_max": max, "xp_default": default })
        })
        .collect();
    Ok(axum::Json(json!({
        "api_version": API_VERSION,
        "server_version": env!("CARGO_PKG_VERSION"),
        "min_app_version_code": state.config.min_app_version_code,
        "registration": if state.config.open_registration { "open" } else { "invite_only" },
        "setup_required": users == 0,
        "languages": i18n::languages(),
        "difficulties": difficulties,
        "push_providers": state.push.iter().map(|p| p.platform()).collect::<Vec<_>>(),
        "avatar_portraits": state.ai.can_paint(),
        "unlocks": {
            "frames": level_unlocks(&game::FRAMES),
            "themes": level_unlocks(&game::THEMES),
            "banners": level_unlocks(&game::BANNERS),
            "epithet_level": game::EPITHET_LEVEL,
            "quest_style_level": game::QUEST_STYLE_LEVEL,
            "free_shield_level": game::FREE_SHIELD_LEVEL,
        },
        "prices": {
            "shield": game::SHIELD_PRICE,
            "max_shields": game::MAX_SHIELDS,
            "pet_food": game::PET_FOOD_PRICE,
        },
        "pet_species": game::PET_SPECIES,
        "categories": game::CATEGORIES,
    })))
}

fn level_unlocks(table: &[(&str, u32)]) -> Vec<Value> {
    table
        .iter()
        .map(|(key, level)| json!({ "key": key, "level": level }))
        .collect()
}
