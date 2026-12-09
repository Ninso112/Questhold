// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Game systems a party turns on and off (ADR 0019).

use axum::http::{Method, StatusCode};
use questhold_server::chronicle;
use serde_json::json;

use crate::common::*;

#[tokio::test]
async fn feature_toggles_switch_systems_off_and_keep_their_data() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    // Parties from before the toggles, and the default profile, have everything on.
    let (_, party) = api.get("/api/v1/party", &bob).await;
    assert!(
        party["features"]
            .as_object()
            .unwrap()
            .values()
            .all(|on| on == true),
        "{party}"
    );
    let (status, _) = toggle(&api, &bob, json!({ "gold": false })).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, res) = toggle(&api, &alice, json!({ "magic": false })).await;
    assert_eq!(
        (status, res["error"]["details"]["fields"].clone()),
        (
            StatusCode::BAD_REQUEST,
            json!({ "features.magic": "unknown" })
        )
    );

    // Bob stakes a bounty; then the party turns gold off, and what needs gold goes with it.
    sqlx::query!("UPDATE users SET gold = 500 WHERE id = ?", bob_id)
        .execute(&api.state.db)
        .await
        .unwrap();
    let dishes = api
        .quest(
            &alice,
            json!({ "title": "Do the dishes", "difficulty": "medium" }),
        )
        .await;
    let bounty = format!("/api/v1/quests/{}/bounty", dishes["id"].as_str().unwrap());
    let (status, _) = api
        .post(&bounty, Some(&bob), json!({ "amount": 100 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, party) = toggle(&api, &alice, json!({ "gold": false })).await;
    assert_eq!(status, StatusCode::OK, "{party}");
    for (feature, on) in [
        ("gold", false),
        ("duels", false),
        ("pets", false),
        ("perks", false),
        ("drops", false),
        ("adventure", false),
        ("boss", true),
        ("swaps", true),
    ] {
        assert_eq!(party["features"][feature], on, "{feature}");
    }

    // Their endpoints say so, in the reader's language.
    let ((status, res), _) = api
        .call_with(Method::GET, "/api/v1/party/rewards", Some(&bob), None, "de")
        .await;
    assert_eq!(
        (
            status,
            res["error"]["code"].as_str(),
            res["error"]["details"]["feature"].as_str()
        ),
        (
            StatusCode::FORBIDDEN,
            Some("feature_disabled"),
            Some("gold")
        )
    );
    assert!(res["error"]["message"].as_str().unwrap().contains("Party"));
    for (uri, feature) in [
        ("/api/v1/party/duels", "duels"),
        ("/api/v1/party/adventure", "adventure"),
    ] {
        let (status, res) = api.get(uri, &bob).await;
        assert_eq!(
            (status, res["error"]["details"]["feature"].as_str()),
            (StatusCode::FORBIDDEN, Some(feature)),
            "{uri}"
        );
    }
    let (status, _) = api.post("/api/v1/me/wheel", Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    // Completing pays XP but no gold, and the bounty goes back to bob.
    let done = api.complete(&alice, &dishes, json!({})).await;
    assert_eq!(done["awards"][0]["amount"], 40, "{done}");
    assert_eq!(done["awards"][0]["gold"], 0, "{done}");
    let (_, me) = api.get("/api/v1/me", &alice).await;
    assert_eq!(
        (me["xp"].clone(), me["gold"].clone()),
        (json!(40), json!(0))
    );
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(me["gold"], 500);
    let (_, feed) = api.get("/api/v1/feed", &bob).await;
    let completed = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "quest_completed")
        .unwrap()
        .clone();
    let uri = format!(
        "/api/v1/feed/{}/reaction",
        completed["id"].as_str().unwrap()
    );
    let (status, _) = api
        .call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "emoji": "🔥", "tip": 10 })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "emoji": "🔥", "tip": 0 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "reactions are core");

    // Turning duels on brings gold back; the others that need gold stay off.
    let (_, party) = toggle(&api, &alice, json!({ "duels": true })).await;
    assert_eq!(
        (
            party["features"]["duels"].clone(),
            party["features"]["gold"].clone(),
            party["features"]["pets"].clone()
        ),
        (json!(true), json!(true), json!(false))
    );
    let (status, duels) = api.get("/api/v1/party/duels", &bob).await;
    assert_eq!(
        (status, duels["items"].clone()),
        (StatusCode::OK, json!([]))
    );

    // Without boss, curses and chronicle nothing is fought, cursed or written; turned on again,
    // the old quest is cursed after all.
    toggle(
        &api,
        &alice,
        json!({ "boss": false, "curses": false, "chronicle": false }),
    )
    .await;
    api.call(
        Method::PATCH,
        "/api/v1/party",
        Some(&alice),
        Some(json!({ "chronicle": { "time": "00:00" } })),
    )
    .await;
    let rotting = api
        .quest(
            &bob,
            json!({ "title": "Fix the shelf", "difficulty": "easy" }),
        )
        .await;
    api.complete(
        &bob,
        &api.quest(
            &bob,
            json!({ "title": "Water plants", "difficulty": "easy" }),
        )
        .await,
        json!({}),
    )
    .await;
    let damage = sqlx::query_scalar!(r#"SELECT SUM(damage) AS "n!: i64" FROM bosses"#)
        .fetch_one(&api.state.db)
        .await
        .unwrap();
    assert_eq!(
        damage, 40,
        "only the quest from before the boss went away hit it"
    );
    let (status, _) = api.get("/api/v1/party/boss", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 4);
    let now = jiff::Timestamp::now();
    assert_eq!(
        questhold_server::play::curse_due(&api.state, later)
            .await
            .unwrap(),
        0
    );
    assert_eq!(chronicle::run_due(&api.state, now).await.unwrap(), 0);
    toggle(&api, &alice, json!({ "curses": true, "chronicle": true })).await;
    assert_eq!(
        questhold_server::play::curse_due(&api.state, later)
            .await
            .unwrap(),
        1
    );
    let (_, quest) = api
        .get(
            &format!("/api/v1/quests/{}", rotting["id"].as_str().unwrap()),
            &bob,
        )
        .await;
    assert!(quest["cursed_at"].is_string(), "{quest}");
    assert!(chronicle::run_due(&api.state, now).await.unwrap() > 0);
}

#[tokio::test]
async fn new_parties_start_from_a_profile() {
    let api = Api::new().await;
    let (alice, ..) = api.register("alice", json!({ "setup_code": SETUP })).await;
    let create = async |profile: &str| {
        api.post(
            "/api/v1/party",
            Some(&alice),
            json!({ "name": "Home", "time_zone": "Europe/Berlin", "profile": profile }),
        )
        .await
    };
    let (status, _) = create("fancy").await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (status, party) = create("standard").await;
    assert_eq!(status, StatusCode::CREATED, "{party}");
    let on: Vec<&str> = party["features"]
        .as_object()
        .unwrap()
        .iter()
        .filter(|(_, on)| **on == true)
        .map(|(k, _)| k.as_str())
        .collect();
    assert_eq!(on, ["achievements", "boss", "chronicle", "gold"]);
    // A plain party shows no shopping list and no boss on the kitchen board.
    let (_, party) = api
        .call(
            Method::PATCH,
            "/api/v1/party",
            Some(&alice),
            Some(json!({ "features": { "gold": false, "boss": false, "achievements": false, "chronicle": false } })),
        )
        .await;
    assert!(
        party["features"]
            .as_object()
            .unwrap()
            .values()
            .all(|on| on == false),
        "{party}"
    );
    let (status, res) = api.get("/api/v1/party/shopping", &alice).await;
    assert_eq!(
        (status, res["error"]["details"]["feature"].as_str()),
        (StatusCode::FORBIDDEN, Some("shopping"))
    );
}
