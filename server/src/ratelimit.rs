// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! In-memory fixed-window rate limiter for sign-in and similar endpoints.
// ponytail: per-process memory, resets on restart; fine for one server instance.

use std::{
    collections::HashMap,
    sync::Mutex,
    time::{Duration, Instant},
};

use axum::http::StatusCode;

use crate::error::AppError;

#[derive(Default)]
pub struct RateLimiter {
    windows: Mutex<HashMap<String, (Instant, u32)>>,
}

impl RateLimiter {
    /// Counts one attempt for `key`; errors with 429 once `max` attempts happened within `window`.
    pub fn check(&self, key: &str, max: u32, window: Duration) -> Result<(), AppError> {
        let now = Instant::now();
        let mut windows = self.windows.lock().expect("rate limiter lock");
        if windows.len() > 10_000 {
            windows.retain(|_, (start, _)| now.duration_since(*start) < window);
        }
        let entry = windows.entry(key.to_owned()).or_insert((now, 0));
        if now.duration_since(entry.0) >= window {
            *entry = (now, 0);
        }
        if entry.1 >= max {
            let wait = window
                .saturating_sub(now.duration_since(entry.0))
                .as_secs()
                .max(1);
            let mut err = AppError::new(StatusCode::TOO_MANY_REQUESTS, "rate_limited");
            err.retry_after = Some(wait);
            return Err(err);
        }
        entry.1 += 1;
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_after_max_and_keys_are_separate() {
        let limiter = RateLimiter::default();
        let w = Duration::from_secs(60);
        assert!(limiter.check("a", 2, w).is_ok());
        assert!(limiter.check("a", 2, w).is_ok());
        let err = limiter.check("a", 2, w).unwrap_err();
        assert_eq!(err.status, StatusCode::TOO_MANY_REQUESTS);
        assert!(err.retry_after.unwrap() >= 1);
        assert!(limiter.check("b", 2, w).is_ok());
        assert!(limiter.check("c", 1, Duration::ZERO).is_ok());
        assert!(limiter.check("c", 1, Duration::ZERO).is_ok());
    }
}
