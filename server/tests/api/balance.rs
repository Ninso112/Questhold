// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! The limits of the game's economy hold (audit section 6): no way around a cap.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

async fn gold(api: &Api, token: &str) -> i64 {
    let (_, me) = api.get("/api/v1/me", token).await;
    me["gold"].as_i64().unwrap()
}

async fn set_gold(api: &Api, gold: i64) {
    sqlx::query("UPDATE users SET gold = ?")
        .bind(gold)
        .execute(&api.state.db)
        .await
        .unwrap();
}

#[tokio::test]
async fn transfers_stay_within_their_limits() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let quest = api
        .quest(&alice, json!({ "title": "Laundry", "difficulty": "easy" }))
        .await;
    api.complete(&alice, &quest, json!({})).await;
    set_gold(&api, 1000).await;
    let (_, feed) = api.get("/api/v1/feed", &bob).await;
    let entry = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["actor_id"] == alice_id.as_str())
        .unwrap()["id"]
        .as_str()
        .unwrap()
        .to_owned();
    let react = |token: String, tip: i64| {
        let uri = format!("/api/v1/feed/{entry}/reaction");
        let api = &api;
        async move {
            api.call(
                Method::PUT,
                &uri,
                Some(&token),
                Some(json!({ "emoji": "🔥", "tip": tip })),
            )
            .await
        }
    };
    let expect = |what: &str, (status, res): (StatusCode, Value), want: StatusCode, code: &str| {
        assert_eq!(
            (status, res["error"]["code"].as_str().unwrap_or("")),
            (want, code),
            "{what}: {res}"
        );
    };
    // Tips: at most 50 at once, 100 per entry, never to oneself.
    let before = (gold(&api, &alice).await, gold(&api, &bob).await);
    expect(
        "tip 51",
        react(bob.clone(), 51).await,
        StatusCode::BAD_REQUEST,
        "validation_failed",
    );
    expect("tip 50", react(bob.clone(), 50).await, StatusCode::OK, "");
    expect(
        "tip 50 again",
        react(bob.clone(), 50).await,
        StatusCode::OK,
        "",
    );
    expect(
        "a tip beyond 100",
        react(bob.clone(), 1).await,
        StatusCode::CONFLICT,
        "tip_limit",
    );
    expect(
        "a tip to oneself",
        react(alice.clone(), 5).await,
        StatusCode::FORBIDDEN,
        "own_activity",
    );
    assert_eq!(
        (gold(&api, &alice).await, gold(&api, &bob).await),
        (before.0 + 100, before.1 - 100)
    );

    // Duels: stake at most 500, at most a week, never against oneself.
    for (what, body) in [
        (
            "stake 501",
            json!({ "opponent_id": bob_id, "stake": 501, "days": 1 }),
        ),
        (
            "against oneself",
            json!({ "opponent_id": alice_id, "stake": 10, "days": 1 }),
        ),
        (
            "8 days",
            json!({ "opponent_id": bob_id, "stake": 10, "days": 8 }),
        ),
    ] {
        let res = api.post("/api/v1/party/duels", Some(&alice), body).await;
        expect(what, res, StatusCode::BAD_REQUEST, "validation_failed");
    }

    // Bounties: at most 10 000, and never more than one holds.
    let open = api
        .quest(&alice, json!({ "title": "Attic", "difficulty": "hard" }))
        .await;
    let uri = format!("/api/v1/quests/{}/bounty", open["id"].as_str().unwrap());
    let res = api
        .post(&uri, Some(&bob), json!({ "amount": 10_001 }))
        .await;
    expect(
        "bounty 10 001",
        res,
        StatusCode::BAD_REQUEST,
        "validation_failed",
    );
    let res = api.post(&uri, Some(&bob), json!({ "amount": 2000 })).await;
    expect(
        "bounty above gold",
        res,
        StatusCode::CONFLICT,
        "not_enough_gold",
    );
    assert_eq!(gold(&api, &bob).await, before.1 - 100);
}

#[tokio::test]
async fn caps_on_shields_pet_food_errands_and_thanks_hold() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    set_gold(&api, 5000).await;
    let code = |res: &Value| res["error"]["code"].as_str().unwrap_or("").to_owned();

    // Streak shields: three held at most.
    for _ in 0..3 {
        let (status, res) = api
            .post("/api/v1/me/shields", Some(&alice), json!({}))
            .await;
        assert_eq!(status, StatusCode::OK, "{res}");
    }
    let (status, res) = api
        .post("/api/v1/me/shields", Some(&alice), json!({}))
        .await;
    assert_eq!(
        (status, code(&res).as_str()),
        (StatusCode::CONFLICT, "too_many_shields")
    );

    // Pet food: two days a meal, at most a week ahead.
    let (status, _) = api
        .call(
            Method::PUT,
            "/api/v1/me/pet",
            Some(&alice),
            Some(json!({ "species": "cat", "name": "Tom" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let mut fed = 0;
    loop {
        let (status, res) = api
            .post("/api/v1/me/pet/feed", Some(&alice), json!({}))
            .await;
        if status != StatusCode::OK {
            assert_eq!(
                (status, code(&res).as_str()),
                (StatusCode::CONFLICT, "pet_full")
            );
            break;
        }
        fed += 1;
        assert!(fed <= 4, "fed more than a week ahead");
    }

    // Shopping errands: 2 XP and 1 gold each, up to 20 XP a day; checking goes on without pay.
    let start = gold(&api, &alice).await;
    for i in 0..12 {
        let (_, item) = api
            .post(
                "/api/v1/party/shopping",
                Some(&alice),
                json!({ "name": format!("Item {i}") }),
            )
            .await;
        let uri = format!("/api/v1/party/shopping/{}", item["id"].as_str().unwrap());
        let (status, _) = api
            .call(
                Method::PUT,
                &uri,
                Some(&alice),
                Some(json!({ "checked": true })),
            )
            .await;
        assert_eq!(status, StatusCode::OK);
    }
    let (_, me) = api.get("/api/v1/me", &alice).await;
    assert_eq!(
        (me["xp"].as_i64(), me["gold"].as_i64()),
        (Some(20), Some(start + 10))
    );

    // Thank-you cards: ten a day.
    for _ in 0..10 {
        let (status, _) = api
            .post(
                "/api/v1/party/thanks",
                Some(&alice),
                json!({ "to": bob_id, "emoji": "🙏", "message": "Thanks!" }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
    }
    let (status, _) = api
        .post(
            "/api/v1/party/thanks",
            Some(&alice),
            json!({ "to": bob_id, "emoji": "🙏", "message": "Thanks!" }),
        )
        .await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
    // Bob's own cards are his own: Alice's limit does not stop him.
    let (status, _) = api
        .post(
            "/api/v1/party/thanks",
            Some(&bob),
            json!({ "to": alice_id(&api, &alice).await, "emoji": "🙏", "message": "Back!" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
}

async fn alice_id(api: &Api, token: &str) -> String {
    let (_, me) = api.get("/api/v1/me", token).await;
    me["user_id"].as_str().unwrap().to_owned()
}
