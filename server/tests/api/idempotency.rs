// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Doing the same thing twice, one after the other or at the same time, counts once.

use axum::http::StatusCode;
use jiff::{SignedDuration, Timestamp};
use questhold_server::{adventure, play, series};
use serde_json::{Value, json};

use crate::common::*;

async fn count(api: &Api, sql: &'static str) -> i64 {
    sqlx::query_scalar(sql)
        .fetch_one(&api.state.db)
        .await
        .unwrap()
}

/// Exactly one of two answers is `ok`, the other `refused`.
fn one_of(a: StatusCode, b: StatusCode, ok: StatusCode, refused: StatusCode) {
    let mut both = [a, b];
    both.sort();
    let mut want = [ok, refused];
    want.sort();
    assert_eq!(both, want);
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn completing_one_quest_twice_at_once_awards_once() {
    let api = Api::new().await;
    let ((alice, _), (bob, _)) = api.party_of_two().await;
    let quest = api
        .quest(&alice, json!({ "title": "Vacuum", "difficulty": "medium" }))
        .await;
    let uri = format!("/api/v1/quests/{}/complete", quest["id"].as_str().unwrap());
    // Two members at once: one completes it, the other is told it is done.
    let ((a, first), (b, _)) = tokio::join!(
        api.post(&uri, Some(&alice), json!({})),
        api.post(&uri, Some(&bob), json!({}))
    );
    one_of(a, b, StatusCode::CREATED, StatusCode::CONFLICT);
    let (winner, loser) = if a == StatusCode::CREATED {
        (&alice, &bob)
    } else {
        (&bob, &alice)
    };
    let (status, _) = api.post(&uri, Some(loser), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    // The winner's retry (an offline app sending again) gets the same completion back.
    let (status, again) = api.post(&uri, Some(winner), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    if a == StatusCode::CREATED {
        assert_eq!(again["completed_at"], first["completed_at"]);
    }
    // The same member twice at once: one completion, one replay.
    let other = api
        .quest(&alice, json!({ "title": "Mop", "difficulty": "medium" }))
        .await;
    let uri = format!("/api/v1/quests/{}/complete", other["id"].as_str().unwrap());
    let ((a, _), (b, _)) = tokio::join!(
        api.post(&uri, Some(&alice), json!({})),
        api.post(&uri, Some(&alice), json!({}))
    );
    one_of(a, b, StatusCode::CREATED, StatusCode::OK);
    assert_eq!(count(&api, "SELECT COUNT(*) FROM xp_awards").await, 2);
    assert_eq!(
        count(&api, "SELECT COUNT(*) FROM quest_completions").await,
        2
    );
    // The party's running total holds each award once (the second one has the combo bonus).
    let (_, party) = api.get("/api/v1/party", &alice).await;
    assert_eq!(
        party["xp"],
        count(&api, "SELECT SUM(amount) FROM xp_awards").await
    );
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn gold_is_spent_once_when_two_requests_race() {
    let api = Api::new().await;
    let ((alice, _), (bob, _)) = api.party_of_two().await;
    sqlx::query("UPDATE users SET gold = 150")
        .execute(&api.state.db)
        .await
        .unwrap();
    let (_, reward) = api
        .post(
            "/api/v1/party/rewards",
            Some(&alice),
            json!({ "title": "Cinema", "cost": 100 }),
        )
        .await;
    let uri = format!(
        "/api/v1/party/rewards/{}/redeem",
        reward["id"].as_str().unwrap()
    );
    let ((a, _), (b, _)) = tokio::join!(
        api.post(&uri, Some(&bob), json!({})),
        api.post(&uri, Some(&bob), json!({}))
    );
    one_of(a, b, StatusCode::CREATED, StatusCode::CONFLICT);
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(me["gold"], 50);

    // The same for a streak shield (150) bought twice with gold for one.
    sqlx::query("UPDATE users SET gold = 200, shields = 0")
        .execute(&api.state.db)
        .await
        .unwrap();
    let ((a, _), (b, _)) = tokio::join!(
        api.post("/api/v1/me/shields", Some(&bob), json!({})),
        api.post("/api/v1/me/shields", Some(&bob), json!({}))
    );
    one_of(a, b, StatusCode::OK, StatusCode::CONFLICT);
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(me["gold"], 50, "{me}");
}

#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn the_wheel_turns_once_a_day_even_when_tapped_twice() {
    let api = Api::new().await;
    let ((alice, _), _) = api.party_of_two().await;
    let quest = api
        .quest(&alice, json!({ "title": "Dust", "difficulty": "easy" }))
        .await;
    api.complete(&alice, &quest, json!({})).await;
    let ((a, _), (b, _)) = tokio::join!(
        api.post("/api/v1/me/wheel", Some(&alice), json!({})),
        api.post("/api/v1/me/wheel", Some(&alice), json!({}))
    );
    one_of(a, b, StatusCode::OK, StatusCode::CONFLICT);
}

#[tokio::test]
async fn scheduler_jobs_run_twice_do_their_work_once() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let now = Timestamp::now();

    // Curses: a forgotten quest is cursed once.
    api.quest(&alice, json!({ "title": "Gutter", "difficulty": "hard" }))
        .await;
    let later = now + SignedDuration::from_hours(24 * 4);
    assert_eq!(play::curse_due(&api.state, later).await.unwrap(), 1);
    assert_eq!(play::curse_due(&api.state, later).await.unwrap(), 0);
    assert_eq!(
        count(
            &api,
            "SELECT COUNT(*) FROM activities WHERE type = 'quest_cursed'"
        )
        .await,
        1
    );

    // Duels: an ended duel pays out once.
    sqlx::query("UPDATE users SET gold = 100")
        .execute(&api.state.db)
        .await
        .unwrap();
    let (status, duel) = api
        .post(
            "/api/v1/party/duels",
            Some(&alice),
            json!({ "opponent_id": bob_id, "stake": 50, "days": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{duel}");
    let (status, _) = api
        .post(
            &format!(
                "/api/v1/party/duels/{}/accept",
                duel["id"].as_str().unwrap()
            ),
            Some(&bob),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let ended = now + SignedDuration::from_hours(25);
    assert_eq!(adventure::settle_duels(&api.state, ended).await.unwrap(), 1);
    assert_eq!(adventure::settle_duels(&api.state, ended).await.unwrap(), 0);
    // A draw returns both stakes: the party still holds 200 gold in all.
    assert_eq!(count(&api, "SELECT SUM(gold) FROM users").await, 200);

    // Events: at most one at a time, however often the job runs.
    for _ in 0..20 {
        adventure::run_events(&api.state, now).await.unwrap();
    }
    assert!(count(&api, "SELECT COUNT(*) FROM events").await <= 1);

    // Series: rolling forward twice adds no second occurrence.
    let (status, quest) = api
        .post(
            "/api/v1/quests",
            Some(&bob),
            json!({ "title": "Water plants", "difficulty": "easy", "due_date": local_day(-2), "recurrence": { "rrule": "FREQ=DAILY" } }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{quest}");
    series::roll_forward(&api.state, now).await.unwrap();
    let open = |list: Vec<Value>| list.iter().filter(|q| q["status"] == "open").count();
    let first = open(occurrences(&api, &bob, &quest["series_id"]).await);
    series::roll_forward(&api.state, now).await.unwrap();
    assert_eq!(
        open(occurrences(&api, &bob, &quest["series_id"]).await),
        first
    );
    assert_eq!(first, 1);
}
