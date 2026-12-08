// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! API integration tests against a temporary SQLite database.

use std::net::SocketAddr;

use axum::{
    Router,
    body::Body,
    extract::ConnectInfo,
    http::{Method, Request, StatusCode},
};
use http_body_util::BodyExt;
use questhold_server::{AppState, app, config::Config, connect};
use serde_json::{Value, json};
use tower::ServiceExt;

const SETUP: &str = "TEST-SETUP";
const PW: &str = "correct horse battery";

struct Api {
    app: Router,
    path: std::path::PathBuf,
}

impl Drop for Api {
    fn drop(&mut self) {
        for suffix in ["", "-wal", "-shm"] {
            let _ = std::fs::remove_file(format!("{}{suffix}", self.path.display()));
        }
    }
}

impl Api {
    async fn new() -> Self {
        let path = std::env::temp_dir().join(format!("questhold-test-{}.db", uuid::Uuid::now_v7()));
        let db = connect(&format!("sqlite://{}", path.display()))
            .await
            .unwrap();
        let config = Config {
            bind: "127.0.0.1:0".parse().unwrap(),
            database_url: String::new(),
            jwt_secret: b"test-secret-test-secret-test-secret".to_vec(),
            open_registration: false,
            setup_code: Some(SETUP.into()),
            trust_proxy: false,
            min_app_version_code: 1,
        };
        Self {
            app: app(AppState::new(db, config)),
            path,
        }
    }

    async fn call(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
    ) -> (StatusCode, Value) {
        self.call_with(method, uri, token, body, "en").await.0
    }

    async fn call_with(
        &self,
        method: Method,
        uri: &str,
        token: Option<&str>,
        body: Option<Value>,
        lang: &str,
    ) -> ((StatusCode, Value), Option<String>) {
        let mut req = Request::builder()
            .method(method)
            .uri(uri)
            .header("accept-language", lang);
        if let Some(token) = token {
            req = req.header("authorization", format!("Bearer {token}"));
        }
        let body = match body {
            Some(b) => {
                req = req.header("content-type", "application/json");
                Body::from(b.to_string())
            }
            None => Body::empty(),
        };
        let mut req = req.body(body).unwrap();
        req.extensions_mut()
            .insert(ConnectInfo(SocketAddr::from(([10, 0, 0, 1], 1234))));
        let res = self.app.clone().oneshot(req).await.unwrap();
        let status = res.status();
        let retry = res
            .headers()
            .get("retry-after")
            .map(|v| v.to_str().unwrap().to_owned());
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        ((status, json), retry)
    }

    async fn post(&self, uri: &str, token: Option<&str>, body: Value) -> (StatusCode, Value) {
        self.call(Method::POST, uri, token, Some(body)).await
    }

    async fn get(&self, uri: &str, token: &str) -> (StatusCode, Value) {
        self.call(Method::GET, uri, Some(token), None).await
    }

    /// Registers a user and returns (access token, refresh token, user id).
    async fn register(&self, username: &str, extra: Value) -> (String, String, String) {
        let mut body = json!({ "username": username, "password": PW, "display_name": username, "locale": "en" });
        body.as_object_mut()
            .unwrap()
            .extend(extra.as_object().unwrap().clone());
        let (status, res) = self.post("/api/v1/auth/register", None, body).await;
        assert_eq!(status, StatusCode::CREATED, "{res}");
        let s = |k: &str| res[k].as_str().unwrap().to_owned();
        (
            s("access_token"),
            s("refresh_token"),
            res["user"]["user_id"].as_str().unwrap().to_owned(),
        )
    }

    /// Admin "alice" with a party and member "bob"; returns their tokens and ids.
    async fn party_of_two(&self) -> ((String, String), (String, String)) {
        let (alice, _, alice_id) = self.register("alice", json!({ "setup_code": SETUP })).await;
        let (status, _) = self
            .post(
                "/api/v1/party",
                Some(&alice),
                json!({ "name": "Home", "time_zone": "Europe/Berlin" }),
            )
            .await;
        assert_eq!(status, StatusCode::CREATED);
        let (_, invite) = self
            .post("/api/v1/party/invites", Some(&alice), json!({}))
            .await;
        let (bob, _, bob_id) = self
            .register("bob", json!({ "invite_code": invite["code"] }))
            .await;
        ((alice, alice_id), (bob, bob_id))
    }

    async fn quest(&self, token: &str, body: Value) -> Value {
        let (status, quest) = self.post("/api/v1/quests", Some(token), body).await;
        assert_eq!(status, StatusCode::CREATED, "{quest}");
        quest
    }
}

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
async fn completing_with_helpers_awards_xp_once() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let quest = api
        .quest(
            &alice,
            json!({ "title": "Do the dishes", "difficulty": "medium", "assignee_id": bob_id }),
        )
        .await;
    assert_eq!(
        (quest["xp_reward"].clone(), quest["story_status"].clone()),
        (json!(40), json!("pending"))
    );
    let complete = format!("/api/v1/quests/{}/complete", quest["id"].as_str().unwrap());
    let accept = format!("/api/v1/quests/{}/accept", quest["id"].as_str().unwrap());

    let (status, res) = api.post(&complete, Some(&alice), json!({})).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::FORBIDDEN, Some("not_assignee"))
    );
    let (status, _) = api.post(&accept, Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (_, accepted) = api.post(&accept, Some(&bob), json!({})).await;
    assert_eq!(accepted["accepted_by"], bob_id.as_str());

    let (status, res) = api
        .post(&complete, Some(&bob), json!({ "helper_ids": [bob_id] }))
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");

    let (status, done) = api
        .post(&complete, Some(&bob), json!({ "helper_ids": [alice_id] }))
        .await;
    assert_eq!(status, StatusCode::CREATED, "{done}");
    let awards = done["awards"].as_array().unwrap();
    assert_eq!(awards.len(), 2);
    assert_eq!(
        (awards[0]["user_id"].as_str(), awards[0]["reason"].as_str()),
        (Some(bob_id.as_str()), Some("completed"))
    );
    assert_eq!(
        (awards[1]["user_id"].as_str(), awards[1]["amount"].clone()),
        (Some(alice_id.as_str()), json!(40))
    );

    // Offline retry by the completer is idempotent, others get a conflict.
    let (status, again) = api
        .post(&complete, Some(&bob), json!({ "helper_ids": [alice_id] }))
        .await;
    assert_eq!((status, again), (StatusCode::OK, done));
    let (status, _) = api.post(&complete, Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api
        .call(
            Method::DELETE,
            &format!("/api/v1/quests/{}", quest["id"].as_str().unwrap()),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT);

    for token in [&alice, &bob] {
        let (_, me) = api.get("/api/v1/me", token).await;
        assert_eq!(me["xp"], 40);
    }
    let (_, open) = api.get("/api/v1/quests", &bob).await;
    assert_eq!(open["items"].as_array().unwrap().len(), 0);
    let (_, completed) = api.get("/api/v1/quests?status=completed", &bob).await;
    assert_eq!(
        completed["items"][0]["completion"]["completed_by"],
        bob_id.as_str()
    );

    // An epic quest for everyone pushes alice over level 2.
    let epic = api
        .quest(
            &bob,
            json!({ "title": "Clean the attic", "difficulty": "epic" }),
        )
        .await;
    let (_, done) = api
        .post(
            &format!("/api/v1/quests/{}/complete", epic["id"].as_str().unwrap()),
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(
        (
            done["awards"][0]["level_before"].clone(),
            done["awards"][0]["level_after"].clone()
        ),
        (json!(1), json!(2))
    );

    let (_, feed) = api.get("/api/v1/feed?limit=3", &alice).await;
    let types: Vec<&str> = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["type"].as_str().unwrap())
        .collect();
    assert_eq!(types, ["level_up", "quest_completed", "quest_created"]);
    assert!(feed["next_cursor"].is_string());
    let (_, older) = api
        .get(
            &format!(
                "/api/v1/feed?cursor={}",
                feed["next_cursor"].as_str().unwrap()
            ),
            &alice,
        )
        .await;
    let first_completion = older["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "quest_completed")
        .unwrap();
    assert_eq!(first_completion["data"]["helper_ids"], json!([alice_id]));
}

#[tokio::test]
async fn quest_list_orders_by_due_date_and_paginates() {
    let api = Api::new().await;
    let ((alice, _), _) = api.party_of_two().await;
    for (title, due) in [
        ("c", Some("2026-03-03")),
        ("none", None),
        ("a", Some("2026-01-01")),
        ("b", Some("2026-02-02")),
    ] {
        api.quest(
            &alice,
            json!({ "title": title, "difficulty": "easy", "due_date": due }),
        )
        .await;
    }
    let mut titles = vec![];
    let mut uri = "/api/v1/quests?limit=3".to_owned();
    loop {
        let (status, page) = api.get(&uri, &alice).await;
        assert_eq!(status, StatusCode::OK, "{page}");
        titles.extend(
            page["items"]
                .as_array()
                .unwrap()
                .iter()
                .map(|q| q["title"].as_str().unwrap().to_owned()),
        );
        match page["next_cursor"].as_str() {
            Some(cursor) => uri = format!("/api/v1/quests?limit=3&cursor={cursor}"),
            None => break,
        }
    }
    assert_eq!(titles, ["a", "b", "c", "none"]);

    let quest = api.quest(&alice, json!({ "title": "x", "difficulty": "easy", "due_date": "2026-07-01", "due_time": "08:00" })).await;
    assert_eq!(quest["due_at"], "2026-07-01T06:00:00Z");
    let uri = format!("/api/v1/quests/{}", quest["id"].as_str().unwrap());
    let (_, edited) = api
        .call(
            Method::PATCH,
            &uri,
            Some(&alice),
            Some(json!({ "due_date": null, "difficulty": "trivial" })),
        )
        .await;
    assert_eq!(
        (
            edited["due_at"].clone(),
            edited["due_time"].clone(),
            edited["xp_reward"].clone()
        ),
        (Value::Null, Value::Null, json!(15))
    );

    let (status, res) = api
        .post(
            "/api/v1/quests",
            Some(&alice),
            json!({ "title": "x", "difficulty": "easy", "due_time": "08:00" }),
        )
        .await;
    assert_eq!(
        (
            status,
            res["error"]["details"]["fields"]["due_time"].as_str()
        ),
        (StatusCode::BAD_REQUEST, Some("requires_due_date"))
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

    // Reusing r1 revokes the whole session, including r2.
    let (status, _) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r1 }))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);
    let (status, _) = api
        .post("/api/v1/auth/refresh", None, json!({ "refresh_token": r2 }))
        .await;
    assert_eq!(status, StatusCode::UNAUTHORIZED);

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
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let uri = format!("/api/v1/party/members/{bob_id}/password-reset");
    let (status, _) = api.post(&uri, Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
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
