// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Cursor paging shared by every list endpoint.

use base64::{Engine, engine::general_purpose::URL_SAFE_NO_PAD as B64};

use crate::error::{AppError, AppResult};

const DEFAULT_LIMIT: i64 = 50;
const MAX_LIMIT: i64 = 200;

pub fn encode_cursor(key: &str, id: &str) -> String {
    B64.encode(format!("{key}|{id}"))
}

pub fn decode_cursor(cursor: &str) -> AppResult<(String, String)> {
    let raw = B64
        .decode(cursor)
        .ok()
        .and_then(|b| String::from_utf8(b).ok());
    raw.and_then(|r| r.split_once('|').map(|(k, i)| (k.to_owned(), i.to_owned())))
        .ok_or_else(|| AppError::invalid("cursor", "invalid"))
}

pub fn check_limit(limit: Option<i64>) -> AppResult<i64> {
    let limit = limit.unwrap_or(DEFAULT_LIMIT);
    if (1..=MAX_LIMIT).contains(&limit) {
        Ok(limit)
    } else {
        Err(AppError::invalid("limit", "out_of_range"))
    }
}

/// Turns `limit + 1` fetched rows into a page and its next cursor.
pub fn page<T>(
    mut rows: Vec<T>,
    limit: i64,
    cursor_of: impl Fn(&T) -> String,
) -> (Vec<T>, Option<String>) {
    let more = rows.len() as i64 > limit;
    rows.truncate(limit as usize);
    let next = if more {
        rows.last().map(cursor_of)
    } else {
        None
    };
    (rows, next)
}
