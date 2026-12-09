// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Private links, backups and push notifications.

use std::{sync::Arc, time::Duration};

use axum::http::{Method, StatusCode};
use questhold_server::app;
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn private_link_calendar_board_and_monthly_stats() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let (_, state) = api.get("/api/v1/me/link", &alice).await;
    assert_eq!(state["active"], false);

    let today = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::UTC)
        .date();
    let yesterday = today.yesterday().unwrap().to_string();
    api.quest(&alice, json!({ "title": "Water <the> plants, now", "difficulty": "easy", "due_date": yesterday, "assignee_id": bob_id }))
        .await;
    api.quest(&alice, json!({ "title": "Dentist", "difficulty": "easy", "due_date": "2099-03-04", "due_time": "09:30" }))
        .await;
    let done = api
        .quest(
            &alice,
            json!({ "title": "Done already", "difficulty": "easy", "due_date": yesterday }),
        )
        .await;
    api.complete(&alice, &done, json!({})).await;
    api.post(
        "/api/v1/party/shopping",
        Some(&bob),
        json!({ "name": "Milk & honey" }),
    )
    .await;

    let (status, link) = api.post("/api/v1/me/link", Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{link}");
    let calendar = link["calendar_path"].as_str().unwrap().to_owned();
    let board = link["board_path"].as_str().unwrap().to_owned();
    let (_, state) = api.get("/api/v1/me/link", &alice).await;
    assert_eq!(state["active"], true);

    let (status, kind, ics) = api.page(&calendar).await;
    assert_eq!(status, StatusCode::OK);
    assert!(kind.starts_with("text/calendar"), "{kind}");
    assert_eq!(ics.matches("BEGIN:VEVENT").count(), 2, "{ics}");
    assert!(ics.contains("SUMMARY:Water <the> plants\\, now"), "{ics}");
    assert!(
        ics.contains(&format!(
            "DTSTART;VALUE=DATE:{}",
            yesterday.replace('-', "")
        )),
        "{ics}"
    );
    assert!(!ics.contains("Done already"));

    let (status, kind, html) = api.page(&board).await;
    assert_eq!(status, StatusCode::OK);
    assert!(kind.starts_with("text/html"), "{kind}");
    assert!(html.contains("Water &lt;the&gt; plants, now"), "{html}");
    assert!(html.contains("class=\"late\""));
    assert!(html.contains("Milk &amp; honey"));
    assert!(!html.contains("Dentist"), "not due yet");

    // A new link replaces the old one; switching it off ends both views.
    let (_, renewed) = api.post("/api/v1/me/link", Some(&alice), json!({})).await;
    assert_eq!(api.page(&calendar).await.0, StatusCode::NOT_FOUND);
    let board = renewed["board_path"].as_str().unwrap().to_owned();
    assert_eq!(api.page(&board).await.0, StatusCode::OK);
    let (status, _) = api
        .call(Method::DELETE, "/api/v1/me/link", Some(&alice), None)
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(api.page(&board).await.0, StatusCode::NOT_FOUND);
    assert_eq!(api.page("/calendar/nothing").await.0, StatusCode::NOT_FOUND);

    let (status, stats) = api.get("/api/v1/party/stats/monthly?months=3", &bob).await;
    assert_eq!(status, StatusCode::OK, "{stats}");
    let months = stats["months"].as_array().unwrap();
    assert_eq!(months.len(), 3);
    let now = &months[2];
    assert_eq!(now["month"], today.strftime("%Y-%m").to_string());
    assert_eq!(now["members"][0]["quests_completed"], 1);
    assert_eq!(now["members"][1]["xp"], 0);
    assert_eq!(now["categories"]["other"], 1, "{now}");
    let (status, _) = api.get("/api/v1/party/stats/monthly?months=25", &bob).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn the_server_admin_backs_up_to_webdav() {
    let api = Api::new().await;
    let ((alice, _), (bob, _)) = api.party_of_two().await;
    let (_, me) = api.get("/api/v1/me", &alice).await;
    assert_eq!(me["server_admin"], true);
    let (status, _) = api.get("/api/v1/admin/backup", &bob).await;
    assert_eq!(status, StatusCode::FORBIDDEN);

    let (_, backup) = api.get("/api/v1/admin/backup", &alice).await;
    assert_eq!(
        (backup["keep"].clone(), backup["last_run"].clone()),
        (json!(7), Value::Null)
    );
    let (status, res) = api
        .call(
            Method::PUT,
            "/api/v1/admin/backup",
            Some(&alice),
            Some(json!({ "webdav_enabled": true, "keep": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");

    let (url, files) = webdav().await;
    let (status, backup) = api
        .call(
            Method::PUT,
            "/api/v1/admin/backup",
            Some(&alice),
            Some(json!({ "webdav_enabled": true, "url": url, "username": "me", "password": "pw", "keep": 2 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{backup}");
    assert_eq!(backup["webdav"]["password_set"], true);
    assert!(backup.to_string().find("\"pw\"").is_none(), "{backup}");

    let (status, backup) = api
        .post("/api/v1/admin/backup/run", Some(&alice), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK, "{backup}");
    assert_eq!(backup["last_run"]["ok"], true, "{backup}");
    assert_eq!(backup["last_run"]["uploaded"], true);
    assert_eq!(backup["local"].as_array().unwrap().len(), 1);
    let mut left = files.lock().unwrap().clone();
    left.sort();
    assert_eq!(left.len(), 3, "{left:?}");
    assert_eq!(left[0], "notes.txt");
    assert_eq!(left[1], "questhold-20200102-030000.db");
    assert!(left[2] > left[1], "the new copy: {left:?}");

    // An unreachable folder is reported, the local copy is still made.
    let (_, _) = api
        .call(
            Method::PUT,
            "/api/v1/admin/backup",
            Some(&alice),
            Some(json!({ "webdav_enabled": true, "url": "http://127.0.0.1:9/dav", "keep": 2 })),
        )
        .await;
    tokio::time::sleep(Duration::from_millis(1100)).await;
    let (_, backup) = api
        .post("/api/v1/admin/backup/run", Some(&alice), json!({}))
        .await;
    assert_eq!(backup["last_run"]["ok"], false, "{backup}");
    assert!(
        backup["last_run"]["error"]
            .as_str()
            .unwrap()
            .contains("WebDAV")
    );
    assert_eq!(backup["local"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn pushes_respect_settings_and_drop_dead_tokens() {
    let mut api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    let (_, meta) = api.get("/api/v1/meta", &alice).await;
    assert_eq!(meta["push_providers"], json!([]));
    let (status, _) = api
        .post(
            "/api/v1/devices",
            Some(&bob),
            json!({ "platform": "fcm", "token": "t" }),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "push is off");

    let recorder = Arc::new(Recorder::default());
    api.state.push = Some(recorder.clone());
    api.app = app(api.state.clone());
    let (_, meta) = api.get("/api/v1/meta", &alice).await;
    assert_eq!(meta["push_providers"], json!(["fcm"]));
    let (status, device) = api
        .post(
            "/api/v1/devices",
            Some(&bob),
            json!({ "platform": "fcm", "token": "bob-phone" }),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    api.post(
        "/api/v1/devices",
        Some(&alice),
        json!({ "platform": "fcm", "token": "alice-phone" }),
    )
    .await;
    api.post(
        "/api/v1/devices",
        Some(&alice),
        json!({ "platform": "fcm", "token": "gone" }),
    )
    .await;

    // A quest for Bob: only Bob hears of it. A quest for everyone: everyone but the creator.
    let (_, quest) = api
        .post(
            "/api/v1/quests",
            Some(&alice),
            json!({ "title": "Dishes", "difficulty": "easy", "assignee_id": bob_id }),
        )
        .await;
    assert_eq!(
        recorder.take(1).await,
        [("bob-phone".into(), "quest_assigned".into())]
    );
    let (_, shared) = api
        .post(
            "/api/v1/quests",
            Some(&bob),
            json!({ "title": "Laundry", "difficulty": "trivial" }),
        )
        .await;
    assert_eq!(
        recorder.take(2).await,
        [
            ("alice-phone".into(), "quest_assigned".into()),
            ("gone".into(), "quest_assigned".into())
        ]
    );

    // Bob completes: Alice hears it; the dead token was removed by the previous push.
    let (status, _) = api
        .post(
            &format!("/api/v1/quests/{}/complete", quest["id"].as_str().unwrap()),
            Some(&bob),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED);
    let sent = recorder.take(1).await;
    assert!(
        sent.contains(&("alice-phone".into(), "quest_completed".into())),
        "{sent:?}"
    );
    assert!(sent.iter().all(|(token, _)| token != "gone"), "{sent:?}");

    // Alice turns completions off; Bob's next completion stays silent for her.
    let (status, me) = api
        .call(
            Method::PATCH,
            "/api/v1/me",
            Some(&alice),
            Some(json!({ "notifications": { "quest_completed": false } })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(me["notifications"]["quest_completed"], false);
    assert_eq!(me["notifications"]["chronicle"], true);
    api.post(
        &format!("/api/v1/quests/{}/complete", shared["id"].as_str().unwrap()),
        Some(&bob),
        json!({}),
    )
    .await;
    let sent = recorder.take(0).await;
    assert!(
        sent.iter().all(|(_, kind)| kind != "quest_completed"),
        "{sent:?}"
    );

    // Signing out on a device removes it; someone else cannot remove it.
    let path = format!("/api/v1/devices/{}", device["id"].as_str().unwrap());
    let (status, _) = api.call(Method::DELETE, &path, Some(&alice), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    let (status, _) = api.call(Method::DELETE, &path, Some(&bob), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
}
