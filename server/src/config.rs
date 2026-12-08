// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Configuration from environment variables (a `.env` file is loaded too).
//! All variables are documented in `server/.env.example`.

use std::{env, net::SocketAddr};

#[derive(Clone, Debug)]
pub struct Config {
    pub bind: SocketAddr,
    pub database_url: String,
    pub jwt_secret: Vec<u8>,
    pub open_registration: bool,
    /// One-time code for the first account; only accepted while the server has no users.
    pub setup_code: Option<String>,
    /// Read the client IP from X-Forwarded-For (only behind a trusted reverse proxy).
    pub trust_proxy: bool,
    pub min_app_version_code: i64,
}

impl Config {
    pub fn from_env() -> Result<Self, String> {
        let var = |name: &str| env::var(name).ok().filter(|v| !v.is_empty());
        let flag =
            |name: &str| var(name).is_some_and(|v| matches!(v.as_str(), "1" | "true" | "yes"));

        let jwt_secret = var("QUESTHOLD_JWT_SECRET").ok_or("QUESTHOLD_JWT_SECRET is required")?;
        if jwt_secret.len() < 32 {
            return Err("QUESTHOLD_JWT_SECRET must be at least 32 characters".into());
        }
        Ok(Self {
            bind: var("QUESTHOLD_BIND")
                .unwrap_or_else(|| "127.0.0.1:8080".into())
                .parse()
                .map_err(|e| format!("QUESTHOLD_BIND: {e}"))?,
            database_url: var("QUESTHOLD_DATABASE_URL")
                .unwrap_or_else(|| "sqlite://questhold.db".into()),
            jwt_secret: jwt_secret.into_bytes(),
            open_registration: flag("QUESTHOLD_OPEN_REGISTRATION"),
            setup_code: var("QUESTHOLD_SETUP_CODE"),
            trust_proxy: flag("QUESTHOLD_TRUST_PROXY"),
            min_app_version_code: var("QUESTHOLD_MIN_APP_VERSION_CODE")
                .map(|v| {
                    v.parse()
                        .map_err(|e| format!("QUESTHOLD_MIN_APP_VERSION_CODE: {e}"))
                })
                .transpose()?
                .unwrap_or(1),
        })
    }
}
