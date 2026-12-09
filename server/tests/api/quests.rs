// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Quests: completion, lists, household, series and the daily limits.

use axum::http::{Method, StatusCode};
use questhold_server::series;
use serde_json::{Value, json};

use crate::common::*;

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
        (Some(alice_id.as_str()), json!(20)),
        "a helper gets half the base XP"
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

    for (token, xp) in [(&alice, 20), (&bob, 40)] {
        let (_, me) = api.get("/api/v1/me", token).await;
        assert_eq!(me["xp"], xp);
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
async fn household_steps_photos_rooms_shopping_and_rest() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;

    // Rooms and templates.
    let (status, kitchen) = api
        .post(
            "/api/v1/party/rooms",
            Some(&alice),
            json!({ "name": "Kitchen", "emoji": "🍳" }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{kitchen}");
    assert_eq!(kitchen["state"], "tidy");
    let kitchen_id = kitchen["id"].as_str().unwrap();
    let (status, template) = api
        .post(
            "/api/v1/party/templates",
            Some(&bob),
            json!({ "title": "Clean up", "difficulty": "easy", "room_id": kitchen_id, "steps": ["Dishes", "Floor"] }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{template}");
    let (_, templates) = api.get("/api/v1/party/templates", &alice).await;
    assert_eq!(templates["items"][0]["steps"], json!(["Dishes", "Floor"]));
    let (_, catalog) = api.get("/api/v1/maintenance", &alice).await;
    assert!(catalog["items"].as_array().unwrap().len() > 5);

    // A quest with steps, a window and a follow-up waiting for it.
    let (status, quest) = api
        .post(
            "/api/v1/quests",
            Some(&alice),
            json!({ "title": "Clean the kitchen", "difficulty": "hard", "room_id": kitchen_id,
                    "steps": ["Dishes", "Counter", "Floor", "Bin"],
                    "window": { "start": "00:00", "end": "23:59", "days": [1, 2, 3, 4, 5, 6, 7] } }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{quest}");
    assert_eq!(quest["in_window"], true);
    assert_eq!(quest["window"]["days"].as_array().unwrap().len(), 7);
    let id = quest["id"].as_str().unwrap().to_owned();
    let (status, follow) = api
        .post(
            "/api/v1/quests",
            Some(&alice),
            json!({ "title": "Mop again", "difficulty": "easy", "blocked_by": id }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{follow}");
    let follow_id = follow["id"].as_str().unwrap().to_owned();
    let (_, open) = api.get("/api/v1/quests", &alice).await;
    assert!(
        open["items"]
            .as_array()
            .unwrap()
            .iter()
            .all(|q| q["id"] != follow_id.as_str())
    );
    let (status, res) = api
        .post(
            &format!("/api/v1/quests/{follow_id}/complete"),
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].clone()),
        (StatusCode::CONFLICT, json!("quest_blocked")),
        "{res}"
    );
    let (status, _) = api
        .call(
            Method::PATCH,
            &format!("/api/v1/quests/{id}"),
            Some(&alice),
            Some(json!({ "blocked_by": follow_id })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "no cycles");

    let steps: Vec<String> = quest["steps"]
        .as_array()
        .unwrap()
        .iter()
        .map(|s| s["id"].as_str().unwrap().to_owned())
        .collect();
    let step = |n: usize| format!("/api/v1/quests/{id}/steps/{}", steps[n]);
    let done = |d: bool| Some(json!({ "done": d }));
    for n in 0..3 {
        let (status, q) = api
            .call(Method::PUT, &step(n), Some(&bob), done(true))
            .await;
        assert_eq!(status, StatusCode::OK, "{q}");
    }
    let (status, _) = api
        .call(Method::PUT, &step(0), Some(&alice), done(false))
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN, "only bob unchecks his step");
    let (status, res) = api
        .post(
            &format!("/api/v1/quests/{id}/complete"),
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].clone()),
        (StatusCode::CONFLICT, json!("steps_open")),
        "{res}"
    );
    let (status, _) = api
        .call(
            Method::PATCH,
            &format!("/api/v1/quests/{id}"),
            Some(&alice),
            Some(json!({ "steps": ["Other"] })),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "steps_started");
    api.call(Method::PUT, &step(3), Some(&alice), done(true))
        .await;

    // Photo proof: 10 % more for the completer.
    let png = tiny_png();
    let (status, q) = api
        .put_bytes(
            &format!("/api/v1/quests/{id}/photo"),
            &alice,
            png,
            "image/png",
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{q}");
    assert_eq!(q["photo"]["user_id"], alice_id.as_str());
    let base = q["xp_award"].as_i64().unwrap();
    let (status, done) = api
        .post(
            &format!("/api/v1/quests/{id}/complete"),
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{done}");
    let xp = |user: &str| {
        done["awards"]
            .as_array()
            .unwrap()
            .iter()
            .find(|a| a["user_id"] == user)
            .unwrap()["amount"]
            .as_i64()
            .unwrap()
    };
    let alice_share = base / 4;
    assert_eq!(xp(&alice_id), alice_share + (alice_share / 10).max(1));
    assert_eq!(xp(&bob_id), base * 3 / 4);
    let (status, _) = api.get(&format!("/api/v1/quests/{id}/photo"), &bob).await;
    assert_eq!(status, StatusCode::OK);
    let (_, open) = api.get("/api/v1/quests", &alice).await;
    assert!(
        open["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|q| q["id"] == follow_id.as_str()),
        "the follow-up appears"
    );
    let (_, rooms) = api.get("/api/v1/party/rooms", &alice).await;
    assert!(rooms["items"][0]["last_done_at"].is_string());

    // Shopping: 2 XP per first check, at most 20 a day.
    let (_, before) = api.get("/api/v1/me", &bob).await;
    for n in 0..12 {
        let (_, item) = api
            .post(
                "/api/v1/party/shopping",
                Some(&alice),
                json!({ "name": format!("Item {n}") }),
            )
            .await;
        let item_id = item["id"].as_str().unwrap();
        let uri = format!("/api/v1/party/shopping/{item_id}");
        api.call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "checked": true })),
        )
        .await;
        api.call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "checked": false })),
        )
        .await;
        let (status, item) = api
            .call(
                Method::PUT,
                &uri,
                Some(&bob),
                Some(json!({ "checked": true })),
            )
            .await;
        assert_eq!(
            (status, item["checked_by"].clone()),
            (StatusCode::OK, json!(bob_id))
        );
    }
    let (_, after) = api.get("/api/v1/me", &bob).await;
    assert_eq!(
        after["xp"].as_i64().unwrap() - before["xp"].as_i64().unwrap(),
        20
    );
    let (status, _) = api
        .call(
            Method::DELETE,
            "/api/v1/party/shopping/checked",
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, list) = api.get("/api/v1/party/shopping", &alice).await;
    assert_eq!(list["items"], json!([]));

    // Rest days.
    let today = jiff::Timestamp::now()
        .to_zoned_datetime(jiff::tz::TimeZone::get("Europe/Berlin").unwrap())
        .date();
    let until = today.checked_add(jiff::Span::new().days(6)).unwrap();
    let (status, me) = api
        .call(
            Method::PUT,
            "/api/v1/me/rest",
            Some(&bob),
            Some(json!({ "from": today.to_string(), "until": until.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["rest"]["until"], until.to_string());
    let past = today.yesterday().unwrap().to_string();
    let (status, _) = api
        .call(
            Method::PUT,
            "/api/v1/me/rest",
            Some(&bob),
            Some(json!({ "from": past, "until": until.to_string() })),
        )
        .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    let (_, me) = api
        .call(Method::DELETE, "/api/v1/me/rest", Some(&bob), None)
        .await;
    assert_eq!(me["rest"], Value::Null);
}

#[tokio::test]
async fn recurring_quests_roll_on_with_streaks() {
    let api = Api::new().await;
    let ((alice, _), _) = api.party_of_two().await;
    let (status, err) = api
        .post("/api/v1/quests", Some(&alice), json!({ "title": "Plants", "difficulty": "easy", "recurrence": { "rrule": "FREQ=DAILY" } }))
        .await;
    assert_eq!(
        (
            status,
            err["error"]["details"]["fields"]["recurrence"].clone()
        ),
        (StatusCode::BAD_REQUEST, json!("requires_due_date")),
        "{err}"
    );
    let (status, err) = api
        .post("/api/v1/quests", Some(&alice), json!({ "title": "Plants", "difficulty": "easy", "due_date": local_day(0), "recurrence": { "rrule": "FREQ=YEARLY" } }))
        .await;
    assert_eq!(
        (
            status,
            err["error"]["details"]["fields"]["recurrence"].clone()
        ),
        (StatusCode::BAD_REQUEST, json!("unsupported_freq")),
        "{err}"
    );

    // Completing an occurrence creates the next one (story copied) and grows the streak.
    let quest = api
        .quest(&alice, json!({ "title": "Plants", "difficulty": "easy", "due_date": local_day(0), "due_time": "09:00", "recurrence": { "rrule": "freq=daily" } }))
        .await;
    let series = quest["series_id"].clone();
    assert_eq!(
        quest["recurrence"],
        json!({ "rrule": "FREQ=DAILY;INTERVAL=1", "streak": 0, "best_streak": 0 })
    );
    let first = api.settled(&alice, quest["id"].as_str().unwrap()).await;
    let uri = format!("/api/v1/quests/{}/complete", quest["id"].as_str().unwrap());
    let (status, _) = api.post(&uri, Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::CREATED);
    let next = occurrences(&api, &alice, &series).await;
    assert_eq!(next.len(), 1);
    assert_eq!(
        (next[0]["due_date"].clone(), next[0]["due_time"].clone()),
        (json!(local_day(1)), json!("09:00"))
    );
    assert_eq!(
        (
            next[0]["recurrence"]["streak"].clone(),
            next[0]["story"].clone()
        ),
        (json!(1), first["story"].clone())
    );

    // Missed occurrences: the open quest moves to the latest due date and the streak breaks.
    let missed = api
        .quest(&alice, json!({ "title": "Bins", "difficulty": "easy", "due_date": local_day(-10), "recurrence": { "rrule": "FREQ=DAILY;INTERVAL=3" } }))
        .await;
    assert_eq!(
        series::roll_forward(&api.state, jiff::Timestamp::now())
            .await
            .unwrap(),
        1
    );
    assert_eq!(
        series::roll_forward(&api.state, jiff::Timestamp::now())
            .await
            .unwrap(),
        0
    );
    let (_, moved) = api
        .get(
            &format!("/api/v1/quests/{}", missed["id"].as_str().unwrap()),
            &alice,
        )
        .await;
    assert_eq!(moved["due_date"], json!(local_day(-1)));

    // Ending the series keeps the quest as a one-off; deleting an occurrence ends its series.
    let id = next[0]["id"].as_str().unwrap();
    let (status, ended) = api
        .call(
            Method::PATCH,
            &format!("/api/v1/quests/{id}"),
            Some(&alice),
            Some(json!({ "recurrence": null })),
        )
        .await;
    assert_eq!(
        (status, ended["recurrence"].clone()),
        (StatusCode::OK, Value::Null)
    );
    api.post(
        &format!("/api/v1/quests/{id}/complete"),
        Some(&alice),
        json!({}),
    )
    .await;
    assert!(occurrences(&api, &alice, &series).await.is_empty());
    let (status, _) = api
        .call(
            Method::DELETE,
            &format!("/api/v1/quests/{}", missed["id"].as_str().unwrap()),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    assert_eq!(
        series::roll_forward(&api.state, jiff::Timestamp::now())
            .await
            .unwrap(),
        0
    );
}

#[tokio::test]
async fn the_errand_cap_counts_the_partys_local_day() {
    let api = Api::new().await;
    let ((alice, _), (bob, bob_id)) = api.party_of_two().await;
    // A zone whose date differs from UTC right now, and an errand cap filled at a moment that is
    // "today" by one clock and "yesterday" by the other.
    let utc = jiff::Timestamp::now().to_zoned_datetime(jiff::tz::TimeZone::UTC);
    let (zone, filled_at, capped) = if utc.hour() >= 12 {
        // UTC-12: midnight UTC today is still yesterday locally, so the cap is free again.
        ("Etc/GMT+12", format!("{}T00:00:01Z", utc.date()), false)
    } else {
        // UTC+12: a minute before midnight UTC yesterday is already today locally.
        (
            "Etc/GMT-12",
            format!("{}T23:59:59Z", utc.date().yesterday().unwrap()),
            true,
        )
    };
    let (status, res) = api
        .call(
            Method::PATCH,
            "/api/v1/party",
            Some(&alice),
            Some(json!({ "time_zone": zone })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{res}");
    let (_, me) = api.get("/api/v1/me", &bob).await;
    sqlx::query(
        "INSERT INTO xp_awards (id, user_id, amount, reason, level_before, level_after, created_at)
         VALUES ('cap', ?, 20, 'errand', 1, 1, ?)",
    )
    .bind(&bob_id)
    .bind(&filled_at)
    .execute(&api.state.db)
    .await
    .unwrap();
    let (_, item) = api
        .post(
            "/api/v1/party/shopping",
            Some(&alice),
            json!({ "name": "Milk" }),
        )
        .await;
    let uri = format!("/api/v1/party/shopping/{}", item["id"].as_str().unwrap());
    api.call(
        Method::PUT,
        &uri,
        Some(&bob),
        Some(json!({ "checked": true })),
    )
    .await;
    let (_, after) = api.get("/api/v1/me", &bob).await;
    let gained = after["xp"].as_i64().unwrap() - me["xp"].as_i64().unwrap();
    assert_eq!(gained, if capped { 0 } else { 2 }, "{zone} {filled_at}");
}

#[tokio::test]
async fn the_daily_cleanup_deletes_only_what_nothing_reads_again() {
    let api = Api::new().await;
    let ((alice, alice_id), _) = api.party_of_two().await;
    let (_, party) = api.get("/api/v1/party", &alice).await;
    let party_id = party["id"].as_str().unwrap().to_owned();
    let db = &api.state.db;
    for (sql, args) in [
        (
            "INSERT INTO refresh_tokens (id, user_id, family_id, token_hash, expires_at, created_at)
             VALUES ('old', ?1, 'f', 'h', '2020-01-02T00:00:00Z', '2020-01-01T00:00:00Z')",
            vec![alice_id.clone()],
        ),
        (
            "INSERT INTO ai_usage (day, party_id, calls) VALUES ('2020-01-01', ?1, 1)",
            vec![party_id.clone()],
        ),
        (
            "INSERT INTO wheel_spins (user_id, day, prize) VALUES (?1, '2020-01-01', '{}')",
            vec![alice_id.clone()],
        ),
        (
            "INSERT INTO events (id, party_id, kind, starts_at, ends_at)
             VALUES ('e', ?1, 'blessing', '2020-01-01T00:00:00Z', '2020-01-01T02:00:00Z')",
            vec![party_id.clone()],
        ),
    ] {
        let mut q = sqlx::query(sql);
        for a in args {
            q = q.bind(a);
        }
        q.execute(db).await.unwrap();
    }
    let deleted = questhold_server::cleanup::run(&api.state, jiff::Timestamp::now())
        .await
        .unwrap();
    assert_eq!(deleted, 4);
    // Today's sessions still work.
    let (status, _) = api.get("/api/v1/me", &alice).await;
    assert_eq!(status, StatusCode::OK);
    let live: i64 =
        sqlx::query_scalar("SELECT COUNT(*) FROM refresh_tokens WHERE revoked_at IS NULL")
            .fetch_one(db)
            .await
            .unwrap();
    assert!(live >= 2, "the members' current refresh tokens stay");
}

#[tokio::test]
async fn quest_xp_beyond_the_daily_soft_cap_pays_a_quarter() {
    let api = Api::new().await;
    let ((alice, _), _) = api.party_of_two().await;
    // Four epic quests: the fourth crosses 600 XP.
    let mut amounts = vec![];
    for i in 0..4 {
        let quest = api
            .quest(
                &alice,
                json!({ "title": format!("Epic {i}"), "difficulty": "epic" }),
            )
            .await;
        let done = api.complete(&alice, &quest, json!({})).await;
        amounts.push(done["awards"][0]["amount"].as_i64().unwrap());
    }
    // The combo adds 5 % per completion in a row (183, 192, 201), before the cap.
    assert_eq!(amounts[..3], [175, 183, 192], "{amounts:?}");
    let earned: i64 = amounts[..3].iter().sum();
    assert_eq!(
        amounts[3],
        questhold_server::game::soft_cap(earned, 201),
        "{amounts:?}"
    );
    // 50 XP left at the full rate, 151 at 25 %.
    assert_eq!(amounts[3], 50 + 151 / 4);
}
