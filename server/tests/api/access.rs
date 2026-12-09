// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Who may do what: members against admin actions, and another party against everything of this one.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

/// Ids of one of everything a party owns.
struct Owned {
    quest: String,
    step: String,
    reward: String,
    redemption: String,
    room: String,
    item: String,
    template: String,
    invite: String,
    activity: String,
    swap: String,
    duel: String,
}

/// Alice (admin) and Bob (member) with one of everything; Bob has gold to spend.
async fn household(api: &Api, alice: &str, bob: &str, bob_id: &str) -> Owned {
    let id = |v: &Value| {
        v["id"]
            .as_str()
            .unwrap_or_else(|| panic!("no id in {v}"))
            .to_owned()
    };
    sqlx::query("UPDATE users SET gold = 1000")
        .execute(&api.state.db)
        .await
        .unwrap();
    let quest = api
        .quest(
            alice,
            json!({ "title": "Sweep", "difficulty": "easy", "steps": ["Hall", "Stairs"], "assignee_id": alice_of(api, alice).await }),
        )
        .await;
    let bobs = api
        .quest(
            bob,
            json!({ "title": "Dishes", "difficulty": "easy", "assignee_id": bob_id }),
        )
        .await;
    let done = api
        .quest(bob, json!({ "title": "Bins", "difficulty": "easy" }))
        .await;
    api.complete(bob, &done, json!({})).await;
    let (_, reward) = api
        .post(
            "/api/v1/party/rewards",
            Some(alice),
            json!({ "title": "Cinema", "cost": 10 }),
        )
        .await;
    let (_, redemption) = api
        .post(
            &format!("/api/v1/party/rewards/{}/redeem", id(&reward)),
            Some(bob),
            json!({}),
        )
        .await;
    let (_, room) = api
        .post(
            "/api/v1/party/rooms",
            Some(alice),
            json!({ "name": "Kitchen", "emoji": "🍳" }),
        )
        .await;
    let (_, item) = api
        .post(
            "/api/v1/party/shopping",
            Some(alice),
            json!({ "name": "Milk" }),
        )
        .await;
    let (_, template) = api
        .post(
            "/api/v1/party/templates",
            Some(alice),
            json!({ "title": "Mop", "difficulty": "easy" }),
        )
        .await;
    let (_, invite) = api
        .post("/api/v1/party/invites", Some(alice), json!({}))
        .await;
    let (_, feed) = api.get("/api/v1/feed", alice).await;
    let (_, swap) = api
        .post(
            "/api/v1/party/swaps",
            Some(bob),
            json!({ "to_user_id": alice_of(api, alice).await, "give_quest_id": id(&bobs), "take_quest_id": id(&quest) }),
        )
        .await;
    let (_, duel) = api
        .post(
            "/api/v1/party/duels",
            Some(alice),
            json!({ "opponent_id": bob_id, "stake": 10, "days": 1 }),
        )
        .await;
    let owned = Owned {
        step: quest["steps"][0]["id"].as_str().unwrap().to_owned(),
        quest: id(&quest),
        reward: id(&reward),
        redemption: id(&redemption),
        room: id(&room),
        item: id(&item),
        template: id(&template),
        invite: id(&invite),
        activity: id(&feed["items"][0]),
        swap: id(&swap),
        duel: id(&duel),
    };
    for (name, value) in [
        ("quest", &owned.quest),
        ("step", &owned.step),
        ("redemption", &owned.redemption),
        ("room", &owned.room),
        ("item", &owned.item),
        ("template", &owned.template),
        ("invite", &owned.invite),
        ("activity", &owned.activity),
        ("swap", &owned.swap),
        ("duel", &owned.duel),
    ] {
        assert!(!value.is_empty(), "no {name}");
    }
    owned
}

async fn alice_of(api: &Api, token: &str) -> String {
    let (_, me) = api.get("/api/v1/me", token).await;
    me["user_id"].as_str().unwrap().to_owned()
}

#[tokio::test]
async fn members_cannot_do_what_only_admins_may() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let o = household(&api, &alice, &bob, &bob_id).await;
    let admin_only: Vec<(Method, String, Option<Value>)> = vec![
        (
            Method::PATCH,
            "/api/v1/party".into(),
            Some(json!({ "name": "Mine" })),
        ),
        (
            Method::PATCH,
            "/api/v1/party".into(),
            Some(json!({ "features": { "gold": false } })),
        ),
        (
            Method::PATCH,
            format!("/api/v1/party/members/{alice_id}"),
            Some(json!({ "party_role": "member" })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/members/{alice_id}"),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/members/{alice_id}/password-reset"),
            None,
        ),
        (Method::GET, "/api/v1/party/invites".into(), None),
        (
            Method::POST,
            "/api/v1/party/invites".into(),
            Some(json!({})),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/invites/{}", o.invite),
            None,
        ),
        (
            Method::POST,
            "/api/v1/party/rewards".into(),
            Some(json!({ "title": "Free", "cost": 1 })),
        ),
        (
            Method::PATCH,
            format!("/api/v1/party/rewards/{}", o.reward),
            Some(json!({ "title": "Free", "cost": 1 })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/rewards/{}", o.reward),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/redemptions/{}", o.redemption),
            None,
        ),
        (
            Method::PUT,
            "/api/v1/party/style".into(),
            Some(json!({ "preset_id": "classic" })),
        ),
        (Method::DELETE, "/api/v1/party/style".into(), None),
        (
            Method::POST,
            "/api/v1/party/style/preview".into(),
            Some(json!({})),
        ),
        (
            Method::POST,
            "/api/v1/party/style/preview-chronicle".into(),
            Some(json!({})),
        ),
        (Method::POST, "/api/v1/party/style/retell".into(), None),
        (Method::GET, "/api/v1/admin/backup".into(), None),
        (Method::POST, "/api/v1/admin/backup/run".into(), None),
    ];
    for (method, uri, body) in admin_only {
        let (status, res) = api.call(method.clone(), &uri, Some(&bob), body).await;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {uri}: {res}");
    }
    // Nothing changed: Alice is still the admin, the reward still on offer, Bob's gold spent once.
    let (_, party) = api.get("/api/v1/party", &alice).await;
    assert_eq!(party["name"], "Home");
    assert_eq!(party["members"][0]["party_role"], "admin");
    let (_, rewards) = api.get("/api/v1/party/rewards", &bob).await;
    assert_eq!(rewards["items"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn another_party_sees_nothing_of_this_one() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let o = household(&api, &alice, &bob, &bob_id).await;
    // Carol joins, leaves and founds her own party, where she is the admin.
    let (_, invite) = api
        .post("/api/v1/party/invites", Some(&alice), json!({}))
        .await;
    let (carol, _, _) = api
        .register("carol", json!({ "invite_code": invite["code"] }))
        .await;
    let (status, _) = api
        .post("/api/v1/party/leave", Some(&carol), json!({}))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api
        .post(
            "/api/v1/party",
            Some(&carol),
            json!({ "name": "Elsewhere", "time_zone": "UTC" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    sqlx::query("UPDATE users SET gold = 1000")
        .execute(&api.state.db)
        .await
        .unwrap();

    let (q, s) = (&o.quest, &o.step);
    let own = api
        .quest(&carol, json!({ "title": "Hers", "difficulty": "easy" }))
        .await;
    let own = own["id"].as_str().unwrap();
    let foreign: Vec<(Method, String, Option<Value>)> = vec![
        (Method::GET, format!("/api/v1/quests/{q}"), None),
        (
            Method::PATCH,
            format!("/api/v1/quests/{q}"),
            Some(json!({ "title": "Mine" })),
        ),
        (Method::DELETE, format!("/api/v1/quests/{q}"), None),
        (Method::POST, format!("/api/v1/quests/{q}/accept"), None),
        (Method::DELETE, format!("/api/v1/quests/{q}/accept"), None),
        (
            Method::POST,
            format!("/api/v1/quests/{q}/complete"),
            Some(json!({})),
        ),
        (
            Method::POST,
            format!("/api/v1/quests/{q}/bounty"),
            Some(json!({ "amount": 5 })),
        ),
        (Method::DELETE, format!("/api/v1/quests/{q}/bounty"), None),
        (
            Method::PUT,
            format!("/api/v1/quests/{q}/steps/{s}"),
            Some(json!({ "done": true })),
        ),
        (Method::GET, format!("/api/v1/quests/{q}/photo"), None),
        (Method::DELETE, format!("/api/v1/quests/{q}/photo"), None),
        (
            Method::PATCH,
            format!("/api/v1/party/members/{bob_id}"),
            Some(json!({ "party_role": "admin" })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/members/{bob_id}"),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/members/{bob_id}/password-reset"),
            None,
        ),
        (
            Method::GET,
            format!("/api/v1/party/members/{bob_id}/profile"),
            None,
        ),
        (
            Method::GET,
            format!("/api/v1/party/members/{bob_id}/deeds"),
            None,
        ),
        (
            Method::GET,
            format!("/api/v1/users/{alice_id}/avatar"),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/invites/{}", o.invite),
            None,
        ),
        (
            Method::PATCH,
            format!("/api/v1/party/rewards/{}", o.reward),
            Some(json!({ "title": "Mine", "cost": 1 })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/rewards/{}", o.reward),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/rewards/{}/redeem", o.reward),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/redemptions/{}", o.redemption),
            None,
        ),
        (
            Method::PUT,
            format!("/api/v1/party/rooms/{}", o.room),
            Some(json!({ "name": "Mine", "emoji": "🏠" })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/rooms/{}", o.room),
            None,
        ),
        (
            Method::PUT,
            format!("/api/v1/party/shopping/{}", o.item),
            Some(json!({ "checked": true })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/shopping/{}", o.item),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/templates/{}", o.template),
            None,
        ),
        (
            Method::PUT,
            format!("/api/v1/feed/{}/reaction", o.activity),
            Some(json!({ "emoji": "🔥", "tip": 5 })),
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/swaps/{}", o.swap),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/swaps/{}/accept", o.swap),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/swaps/{}/decline", o.swap),
            None,
        ),
        (
            Method::DELETE,
            format!("/api/v1/party/duels/{}", o.duel),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/duels/{}/accept", o.duel),
            None,
        ),
        (
            Method::POST,
            format!("/api/v1/party/duels/{}/decline", o.duel),
            None,
        ),
        (
            Method::POST,
            "/api/v1/party/duels".into(),
            Some(json!({ "opponent_id": bob_id, "stake": 0, "days": 1 })),
        ),
        (
            Method::POST,
            "/api/v1/party/thanks".into(),
            Some(json!({ "to": bob_id, "emoji": "🙏", "message": "hi" })),
        ),
        (
            Method::POST,
            "/api/v1/party/swaps".into(),
            Some(json!({ "to_user_id": bob_id, "give_quest_id": own, "take_quest_id": q })),
        ),
    ];
    for (method, uri, body) in foreign {
        let (status, res) = api.call(method.clone(), &uri, Some(&carol), body).await;
        // Naming someone of another party in a body is a validation error; any id in the path is unknown.
        let expected = if method == Method::POST && body_names_a_member(&uri) {
            StatusCode::BAD_REQUEST
        } else {
            StatusCode::NOT_FOUND
        };
        assert_eq!(status, expected, "{method} {uri}: {res}");
    }
    // Party A is untouched.
    let (_, quest) = api.get(&format!("/api/v1/quests/{q}"), &alice).await;
    assert_eq!(
        (quest["title"].as_str(), quest["status"].as_str()),
        (Some("Sweep"), Some("open"))
    );
    let (_, party) = api.get("/api/v1/party", &alice).await;
    assert_eq!(party["members"].as_array().unwrap().len(), 2);
    let (_, rooms) = api.get("/api/v1/party/rooms", &alice).await;
    assert_eq!(rooms["items"][0]["name"], "Kitchen");
}

fn body_names_a_member(uri: &str) -> bool {
    [
        "/api/v1/party/duels",
        "/api/v1/party/thanks",
        "/api/v1/party/swaps",
    ]
    .contains(&uri)
}
