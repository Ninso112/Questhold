// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Upgrading a database from an earlier release keeps its data.

use std::{borrow::Cow, str::FromStr};

use axum::http::{Method, StatusCode};
use questhold_server::{
    auth::{create_access_token, hash_password},
    config::AiConfig,
};
use serde_json::json;
use sqlx::sqlite::{SqliteConnectOptions, SqlitePool};

use crate::common::*;

/// The last migration that v0.1.2 shipped.
const V0_1_2: i64 = 11;

#[tokio::test]
async fn a_v0_1_2_database_upgrades_with_its_data() {
    let path = temp_db();
    let options = SqliteConnectOptions::from_str(&format!("sqlite://{}", path.display()))
        .unwrap()
        .create_if_missing(true)
        .foreign_keys(true);
    let old = SqlitePool::connect_with(options).await.unwrap();
    let mut migrator = sqlx::migrate!();
    migrator.migrations = Cow::Owned(
        migrator
            .migrations
            .iter()
            .filter(|m| m.version <= V0_1_2)
            .cloned()
            .collect(),
    );
    migrator.run(&old).await.unwrap();

    // What a v0.1.2 household holds: two members, a completed quest with a helper, an open quest
    // and an errand (errands never count towards the party's XP).
    let hash = hash_password(PW.into()).await.unwrap();
    let now = "2026-12-01T10:00:00Z";
    sqlx::query("INSERT INTO parties (id, name, time_zone, created_at) VALUES ('p1', 'Home', 'Europe/Berlin', ?)")
        .bind(now)
        .execute(&old)
        .await
        .unwrap();
    for (id, name, role, xp) in [("u1", "alice", "admin", 130), ("u2", "bob", "member", 17)] {
        sqlx::query(
            "INSERT INTO users (id, username, display_name, password_hash, locale, party_id, party_role, joined_at, xp, created_at)
             VALUES (?, ?, ?, ?, 'en', 'p1', ?, ?, ?, ?)",
        )
        .bind(id)
        .bind(name)
        .bind(name)
        .bind(&hash)
        .bind(role)
        .bind(now)
        .bind(xp)
        .bind(now)
        .execute(&old)
        .await
        .unwrap();
    }
    for (id, status, xp) in [
        ("q1", "completed", 100),
        ("q2", "completed", 30),
        ("q3", "open", 50),
    ] {
        sqlx::query(
            "INSERT INTO quests (id, party_id, created_by, title, difficulty, xp_reward, status, story_status, created_at, updated_at)
             VALUES (?, 'p1', 'u1', ?, 'medium', ?, ?, 'fallback', ?, ?)",
        )
        .bind(id)
        .bind(format!("Quest {id}"))
        .bind(xp)
        .bind(status)
        .bind(now)
        .bind(now)
        .execute(&old)
        .await
        .unwrap();
    }
    for quest in ["q1", "q2"] {
        sqlx::query("INSERT INTO quest_completions (quest_id, completed_by, completed_at) VALUES (?, 'u1', ?)")
            .bind(quest)
            .bind(now)
            .execute(&old)
            .await
            .unwrap();
    }
    for (id, user, quest, reason, amount) in [
        ("a1", "u1", Some("q1"), "completed", 100),
        ("a2", "u2", Some("q1"), "helped", 15),
        ("a3", "u1", Some("q2"), "completed", 30),
        ("a4", "u2", None, "errand", 2),
    ] {
        sqlx::query(
            "INSERT INTO xp_awards (id, user_id, quest_id, reason, amount, level_before, level_after, created_at)
             VALUES (?, ?, ?, ?, ?, 1, 1, ?)",
        )
        .bind(id)
        .bind(user)
        .bind(quest)
        .bind(reason)
        .bind(amount)
        .bind(now)
        .execute(&old)
        .await
        .unwrap();
    }
    old.close().await;

    // The current server migrates on start.
    let api = Api::open(path, None, AiConfig::default()).await;
    let alice = create_access_token(&api.state.config.jwt_secret, "u1");
    let (status, party) = api.get("/api/v1/party", &alice).await;
    assert_eq!(status, StatusCode::OK, "{party}");
    assert_eq!(party["name"], "Home");
    assert_eq!(party["members"].as_array().unwrap().len(), 2);
    // Backfilled from the quests' awards; the errand stays out.
    assert_eq!(party["xp"], 145);
    // Existing parties keep every game system.
    assert!(
        party["features"]
            .as_object()
            .unwrap()
            .values()
            .all(|on| on == true),
        "{party}"
    );

    let (_, me) = api.get("/api/v1/me", &alice).await;
    assert_eq!(me["xp"], 130);
    let (_, done) = api.get("/api/v1/quests?status=completed", &alice).await;
    assert_eq!(done["items"].as_array().unwrap().len(), 2);

    // The open quest still completes, and the running total moves on from the backfill.
    let (status, completion) = api
        .post("/api/v1/quests/q3/complete", Some(&alice), json!({}))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{completion}");
    let (_, party) = api.get("/api/v1/party", &alice).await;
    assert_eq!(
        party["xp"],
        145 + completion["awards"][0]["amount"].as_i64().unwrap()
    );
    let (status, _) = api
        .call(
            Method::POST,
            "/api/v1/auth/login",
            None,
            Some(json!({ "login": "bob", "password": PW })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}
