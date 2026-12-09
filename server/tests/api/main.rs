// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! API integration tests against a temporary SQLite database, one module per area.

mod common;
mod contract;

mod access;
mod auth;
mod balance;
mod clients;
mod features;
mod game;
mod idempotency;
mod migrations;
mod quests;
mod stories;
