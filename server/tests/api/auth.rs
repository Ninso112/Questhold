// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Accounts, sign-in, invites, roles and rate limits.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn registration_requires_invite_or_setup_code() {
    let api = Api::new().await;
    let (_, meta) = api.call(Method::GET, "/api/v1/meta", None, None).await;
    assert_eq!(meta["setup_required"], true);
    assert_eq!(meta["registration"], "invite_only");
    assert!(meta["languages"].as_array().unwrap().contains(&json!("de")));

    let body = json!({ "username": "eve", "password": PW, "display_name": "Eve", "locale": "en" });
    let (status, res) = api.post("/api/v1/auth/register", None, body.clone()).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("invite_required"))
    );
    let mut wrong = body.clone();
    wrong["setup_code"] = json!("WRONG");
    let (status, _) = api.post("/api/v1/auth/register", None, wrong).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (token, _, _) = api
        .register("alice", json!({ "setup_code": SETUP.to_lowercase() }))
        .await;
    let (_, me) = api.get("/api/v1/me", &token).await;
    assert_eq!(
        (
            me["party_id"].clone(),
            me["level"].clone(),
            me["title_key"].clone()
        ),
        (Value::Null, json!(1), json!("novice"))
    );

    // The setup code works only while there are no users.
    let mut again = body.clone();
    again["setup_code"] = json!(SETUP);
    let (status, res) = api.post("/api/v1/auth/register", None, again).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("setup_code_invalid"))
    );

    let (status, res) = api.get("/api/v1/party", &token).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("no_party"))
    );
}

#[tokio::test]
async fn invites_and_roles() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let (_, party) = api.get("/api/v1/party", &bob).await;
    assert_eq!(party["members"].as_array().unwrap().len(), 2);
    assert_eq!(party["members"][1]["party_role"], "member");

    let (status, _) = api.get("/api/v1/party/invites", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // The single-use invite is used up.
    let (_, invites) = api.get("/api/v1/party/invites", &alice).await;
    assert_eq!(invites["items"].as_array().unwrap().len(), 0);

    let (_, invite) = api
        .post(
            "/api/v1/party/invites",
            Some(&alice),
            json!({ "max_uses": 2 }),
        )
        .await;
    let typed = invite["code"]
        .as_str()
        .unwrap()
        .to_lowercase()
        .replace('-', " ");
    let (carol, _, _) = api.register("carol", json!({ "invite_code": typed })).await;
    let (status, res) = api
        .post(
            "/api/v1/party",
            Some(&carol),
            json!({ "name": "Other", "time_zone": "UTC" }),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("already_in_party"))
    );

    let uri = format!("/api/v1/party/members/{bob_id}");
    let (status, member) = api
        .call(
            Method::PATCH,
            &uri,
            Some(&alice),
            Some(json!({ "party_role": "admin" })),
        )
        .await;
    assert_eq!(
        (status, member["party_role"].as_str()),
        (StatusCode::OK, Some("admin"))
    );
}

#[tokio::test]
async fn refresh_tokens_rotate_and_detect_reuse() {
    let api = Api::new().await;
    let (_, r1, _) = api.register("alice", json!({ "setup_code": SETUP })).await;
    let (status, res) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r1 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let r2 = res["refresh_token"].as_str().unwrap().to_owned();
    assert_ne!(r1, r2);

    // Right after the rotation r1 works once more (the answer may have been lost); r2, never
    // seen by that client, is revoked, and r3 takes over.
    let (status, res) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r1 }))
        .await;
    assert_eq!(status, StatusCode::OK);
    let r3 = res["refresh_token"].as_str().unwrap().to_owned();
    // Later reuse of r1 revokes the whole session, including r3.
    sqlx::query("UPDATE refresh_tokens SET created_at = '2020-01-01T00:00:00Z'")
        .execute(&api.state.db)
        .await
        .unwrap();
    let (status, _) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r1 }))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    for token in [r2, r3] {
        let (status, _) = api
            .post(
                "/api/v1/auth/refresh",
                None,
                json!({ "refresh_token": token }),
            )
            .await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }

    let (status, res) = api
        .post(
            "/api/v1/auth/login",
            None,
            json!({ "login": "ALICE", "password": PW }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let r3 = res["refresh_token"].as_str().unwrap().to_owned();
    let (status, _) = api
        .post("/api/v1/auth/logout", None, json!({ "refresh_token": r3 }))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r3 }))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn admin_reset_code_sets_new_password() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let uri = format!("/api/v1/party/members/{bob_id}/password-reset");
    let (status, _) = api.post(&uri, Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    // Even as admin, bob gets no reset code for alice, the server admin.
    let (status, _) = api
        .call(
            Method::PATCH,
            &format!("/api/v1/party/members/{bob_id}"),
            Some(&alice),
            Some(json!({ "party_role": "admin" })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, res) = api
        .post(
            &format!("/api/v1/party/members/{alice_id}/password-reset"),
            Some(&bob),
            json!({}),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("server_admin_protected"))
    );
    let (status, reset) = api.post(&uri, Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::CREATED);
    let body =
        json!({ "username": "Bob", "code": reset["code"], "new_password": "a brand new password" });
    let (status, _) = api
        .post("/api/v1/auth/password-reset", None, body.clone())
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, res) = api.post("/api/v1/auth/password-reset", None, body).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("reset_code_invalid"))
    );

    let (status, _) = api
        .post(
            "/api/v1/auth/login",
            None,
            json!({ "login": "bob", "password": PW }),
        )
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api
        .post(
            "/api/v1/auth/login",
            None,
            json!({ "login": "bob", "password": "a brand new password" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn leaving_and_deleting() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let quest = api
        .quest(
            &alice,
            json!({ "title": "Mop", "difficulty": "easy", "assignee_id": bob_id }),
        )
        .await;

    let (status, res) = api
        .post("/api/v1/party/leave", Some(&alice), json!({}))
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("last_admin"))
    );

    // Bob leaves: his assignment is released, the quest stays with the party.
    let (status, _) = api.post("/api/v1/party/leave", Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, quest) = api
        .get(
            &format!("/api/v1/quests/{}", quest["id"].as_str().unwrap()),
            &alice,
        )
        .await;
    assert_eq!(quest["assignee_id"], Value::Null);

    // Bob deletes his account; alice as last member deletes the party by leaving.
    let (status, _) = api
        .call(
            Method::DELETE,
            "/api/v1/me",
            Some(&bob),
            Some(json!({ "password": "wrong password" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            Method::DELETE,
            "/api/v1/me",
            Some(&bob),
            Some(json!({ "password": PW })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/api/v1/me", &bob).await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api
        .post("/api/v1/party/leave", Some(&alice), json!({}))
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, _) = api.get("/api/v1/feed", &alice).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn errors_are_localized_and_rate_limited() {
    let api = Api::new().await;
    let ((status, res), _) = api
        .call_with(Method::GET, "/api/v1/me", None, None, "de-DE,de;q=0.9")
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    assert_eq!(res["error"]["message"], "Bitte melde dich erneut an.");

    let (status, res) = api.call(Method::GET, "/api/v1/nope", None, None).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::NOT_FOUND, Some("not_found"))
    );

    let (status, res) = api
        .post("/api/v1/auth/login", None, json!({ "login": 5 }))
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::BAD_REQUEST, Some("validation_failed"))
    );

    let wrong = json!({ "login": "nobody", "password": "wrong password" });
    for _ in 0..10 {
        let (status, _) = api.post("/api/v1/auth/login", None, wrong.clone()).await;
        assert_eq!(status, StatusCode::UNAUTHORIZED);
    }
    let ((status, res), retry) = api
        .call_with(Method::POST, "/api/v1/auth/login", None, Some(wrong), "en")
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::TOO_MANY_REQUESTS, Some("rate_limited"))
    );
    assert!(retry.is_some());
}

#[tokio::test]
async fn password_guessing_and_link_polling_are_rate_limited() {
    let api = Api::new().await;
    let ((alice, _), _) = api.party_of_two().await;
    let guess =
        json!({ "current_password": "wrong password!", "new_password": "a brand new password" });
    for _ in 0..10 {
        let (status, _) = api
            .post("/api/v1/me/password", Some(&alice), guess.clone())
            .await;
        assert_ne!(status, StatusCode::TOO_MANY_REQUESTS);
    }
    let (status, _) = api.post("/api/v1/me/password", Some(&alice), guess).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);

    for _ in 0..60 {
        let (status, _) = api.call(Method::GET, "/board/unknown", None, None).await;
        assert_eq!(status, StatusCode::NOT_FOUND);
    }
    let (status, _) = api.call(Method::GET, "/board/unknown", None, None).await;
    assert_eq!(status, StatusCode::TOO_MANY_REQUESTS);
}
