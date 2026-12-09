// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

//! Game systems: gold, rewards, boss, shop, pets, swaps, curses, perks and the adventure.

use axum::http::{Method, StatusCode};
use serde_json::{Value, json};

use crate::common::*;

#[tokio::test]
async fn adventure_perks_duels_and_praise() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    sqlx::query("UPDATE users SET gold = 5000, xp = 2000")
        .execute(&api.state.db)
        .await
        .unwrap();
    let gold = |me: &Value| me["gold"].as_i64().unwrap();

    // Talents and consumables.
    let (_, me) = api.get("/api/v1/me", &alice).await;
    let points = me["talent_points"].as_i64().unwrap();
    assert!(points > 0, "{me}");
    let (status, me) = api
        .call(
            Method::PUT,
            "/api/v1/me/talents/diligence",
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{me}");
    assert_eq!(me["talent_points"].as_i64().unwrap(), points - 1);
    let (status, me) = api
        .post(
            "/api/v1/me/consumables/xp_potion/buy",
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!((status, gold(&me)), (StatusCode::OK, 5000 - 80), "{me}");
    let (status, _) = api
        .post(
            "/api/v1/me/consumables/xp_potion/use",
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, res) = api
        .post(
            "/api/v1/me/consumables/xp_potion/use",
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].clone()),
        (StatusCode::CONFLICT, json!("already_active"))
    );
    let (_, catalog) = api.get("/api/v1/items", &alice).await;
    assert_eq!(catalog["consumables"].as_array().unwrap().len(), 3);

    // A completion with the potion and the talent.
    let quest = |title: &str| {
        api.post(
            "/api/v1/quests",
            Some(&alice),
            json!({ "title": title, "difficulty": "hard" }),
        )
    };
    let (_, q) = quest("Scrub the oven").await;
    let id = q["id"].as_str().unwrap().to_owned();
    let base = q["xp_award"].as_i64().unwrap();
    let (status, done) = api
        .post(
            &format!("/api/v1/quests/{id}/complete"),
            Some(&alice),
            json!({}),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{done}");
    let sources: Vec<&str> = done["bonuses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["source"].as_str().unwrap())
        .collect();
    assert_eq!(sources, ["talent", "xp_potion"], "{done}");
    assert_eq!(
        done["awards"][0]["amount"].as_i64().unwrap(),
        base + base * 52 / 100
    );
    let (_, me) = api.get("/api/v1/me", &alice).await;
    assert_eq!(me["consumables"], json!([]), "the potion is used up");

    // The wheel, once a day after a quest.
    assert_eq!(me["wheel_ready"], true);
    let (status, spun) = api.post("/api/v1/me/wheel", Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::OK, "{spun}");
    assert!(spun["prize"]["kind"].is_string());
    let (status, _) = api.post("/api/v1/me/wheel", Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api.post("/api/v1/me/wheel", Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::CONFLICT, "bob has done nothing today");

    // The party's adventure.
    let (status, adv) = api.get("/api/v1/party/adventure", &bob).await;
    assert_eq!(status, StatusCode::OK, "{adv}");
    let total = done["awards"][0]["amount"].as_i64().unwrap();
    assert_eq!(adv["campaign"][0]["progress"].as_i64().unwrap(), total);
    assert_eq!(adv["campaign"][0]["goal"], 800);
    assert!(adv["campaign"][0]["title"].as_str().unwrap().len() > 3);
    assert_eq!(adv["orders"].as_array().unwrap().len(), 3);
    assert_eq!(adv["season"]["xp"].as_i64().unwrap(), total);
    assert_eq!(adv["event"], Value::Null);
    let (_, before) = api.get("/api/v1/me", &bob).await;
    let (status, adv) = api
        .post(
            "/api/v1/party/buildings/library/donate",
            Some(&bob),
            json!({ "amount": 600 }),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{adv}");
    assert_eq!(
        (
            adv["buildings"][0]["level"].clone(),
            adv["buildings"][0]["funds"].clone()
        ),
        (json!(1), json!(100))
    );
    let (_, after) = api.get("/api/v1/me", &bob).await;
    assert_eq!(gold(&before) - gold(&after), 600);
    let party_id = me["party_id"].as_str().unwrap().to_owned();
    let mut conn = api.state.db.acquire().await.unwrap();
    questhold_server::adventure::start_event(
        &mut conn,
        &party_id,
        "golden_hour",
        jiff::Timestamp::now(),
    )
    .await
    .unwrap();
    drop(conn);
    let (_, adv) = api.get("/api/v1/party/adventure", &bob).await;
    assert_eq!(adv["event"]["kind"], "golden_hour");

    // A duel: alice wins it with another quest.
    let (status, duel) = api
        .post(
            "/api/v1/party/duels",
            Some(&alice),
            json!({ "opponent_id": bob_id, "stake": 100, "days": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{duel}");
    let duel_id = duel["id"].as_str().unwrap().to_owned();
    let (status, _) = api
        .post(
            "/api/v1/party/duels",
            Some(&bob),
            json!({ "opponent_id": alice_id, "stake": 0, "days": 1 }),
        )
        .await;
    assert_eq!(status, StatusCode::CONFLICT, "duel_running");
    let (status, duel) = api
        .post(
            &format!("/api/v1/party/duels/{duel_id}/accept"),
            Some(&bob),
            json!({}),
        )
        .await;
    assert_eq!(
        (status, duel["status"].clone()),
        (StatusCode::OK, json!("running")),
        "{duel}"
    );
    let (_, q2) = quest("Mop the hall").await;
    let q2 = q2["id"].as_str().unwrap().to_owned();
    let (_, done) = api
        .post(
            &format!("/api/v1/quests/{q2}/complete"),
            Some(&alice),
            json!({}),
        )
        .await;
    let sources: Vec<&str> = done["bonuses"]
        .as_array()
        .unwrap()
        .iter()
        .map(|b| b["source"].as_str().unwrap())
        .collect();
    assert_eq!(
        sources,
        ["talent", "building", "combo", "golden_hour"],
        "{done}"
    );
    let (_, alice_before) = api.get("/api/v1/me", &alice).await;
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(25);
    assert_eq!(
        questhold_server::adventure::settle_duels(&api.state, later)
            .await
            .unwrap(),
        1
    );
    let (_, alice_after) = api.get("/api/v1/me", &alice).await;
    assert_eq!(gold(&alice_after) - gold(&alice_before), 200);
    let (_, adv) = api.get("/api/v1/party/adventure", &alice).await;
    assert_eq!(adv["duels"][0]["winner_id"], alice_id.as_str());

    // Praise: a reaction with a tip, and a thank-you card.
    let (_, feed) = api.get("/api/v1/feed", &bob).await;
    let completed = feed["items"]
        .as_array()
        .unwrap()
        .iter()
        .find(|a| a["type"] == "quest_completed")
        .unwrap()
        .clone();
    let activity = completed["id"].as_str().unwrap();
    let uri = format!("/api/v1/feed/{activity}/reaction");
    let (status, entry) = api
        .call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "emoji": "🔥", "tip": 10 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK, "{entry}");
    assert_eq!(
        entry["reactions"],
        json!([{ "user_id": bob_id, "emoji": "🔥", "tip": 10 }])
    );
    let (_, alice_tipped) = api.get("/api/v1/me", &alice).await;
    assert_eq!(gold(&alice_tipped) - gold(&alice_after), 10);
    let (status, _) = api
        .call(
            Method::PUT,
            &uri,
            Some(&alice),
            Some(json!({ "emoji": "👏" })),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, _) = api
        .call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "emoji": "🔥", "tip": 50 })),
        )
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, res) = api
        .call(
            Method::PUT,
            &uri,
            Some(&bob),
            Some(json!({ "emoji": "🔥", "tip": 50 })),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].clone()),
        (StatusCode::CONFLICT, json!("tip_limit"))
    );
    let (status, card) = api
        .post(
            "/api/v1/party/thanks",
            Some(&alice),
            json!({ "to": bob_id, "emoji": "💐", "message": "Thanks for the dishes!" }),
        )
        .await;
    assert_eq!(
        (status, card["type"].clone()),
        (StatusCode::CREATED, json!("thanks")),
        "{card}"
    );
    let (_, feed) = api.get("/api/v1/feed", &bob).await;
    assert_eq!(feed["items"][0]["type"], "thanks");
    assert_eq!(feed["items"][0]["reactions"], json!([]));
}

#[tokio::test]
async fn heroes_gold_rewards_and_bounties() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let (_, meta) = api.call(Method::GET, "/api/v1/meta", None, None).await;
    assert_eq!(meta["avatar_portraits"], false);
    assert_eq!(meta["unlocks"]["epithet_level"], 5);

    // Bob puts 10 gold on a quest he can't afford yet.
    let dishes = api
        .quest(
            &alice,
            json!({ "title": "Do the dishes", "difficulty": "medium" }),
        )
        .await;
    let bounty = format!("/api/v1/quests/{}/bounty", dishes["id"].as_str().unwrap());
    let (status, res) = api.post(&bounty, Some(&bob), json!({ "amount": 10 })).await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("not_enough_gold"))
    );

    // Alice completes with bob's help: 40 gold for her, 20 (half the XP) for the helper.
    api.complete(&alice, &dishes, json!({ "helper_ids": [bob_id] }))
        .await;
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(
        (me["xp"].clone(), me["gold"].clone()),
        (json!(20), json!(20))
    );

    // A bounty goes to whoever completes the quest; deleting refunds it.
    let floor = api
        .quest(
            &alice,
            json!({ "title": "Mop the floor", "difficulty": "easy" }),
        )
        .await;
    let bounty = format!("/api/v1/quests/{}/bounty", floor["id"].as_str().unwrap());
    let (status, q) = api.post(&bounty, Some(&bob), json!({ "amount": 10 })).await;
    assert_eq!(
        (status, q["bounty"]["total"].clone()),
        (StatusCode::OK, json!(10)),
        "{q}"
    );
    let done = api.complete(&alice, &floor, json!({})).await;
    assert_eq!(done["bounty"], 10, "{done}");
    let (_, me) = api.get("/api/v1/me", &alice).await;
    // 20 gold for the quest: the combo's 5 % (second completion in a row) is XP only (audit B1).
    assert_eq!(
        (me["xp"].clone(), me["gold"].clone()),
        (json!(40 + 21), json!(40 + 20 + 10))
    );

    // Rewards: admins create them, members redeem them with gold, admins can undo.
    let (status, _) = api
        .post(
            "/api/v1/party/rewards",
            Some(&bob),
            json!({ "title": "Film night", "cost": 30 }),
        )
        .await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, reward) = api
        .post(
            "/api/v1/party/rewards",
            Some(&alice),
            json!({ "title": "Film night", "cost": 10 }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{reward}");
    let redeem = format!(
        "/api/v1/party/rewards/{}/redeem",
        reward["id"].as_str().unwrap()
    );
    let (status, redemption) = api.post(&redeem, Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::CREATED, "{redemption}");
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(me["gold"], 0);
    let (status, _) = api
        .call(
            Method::DELETE,
            &format!(
                "/api/v1/party/redemptions/{}",
                redemption["id"].as_str().unwrap()
            ),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (_, me) = api.get("/api/v1/me", &bob).await;
    assert_eq!(me["gold"], 10);

    // Epithets and frames wait for their level.
    let (status, res) = api
        .call(
            Method::PATCH,
            "/api/v1/me",
            Some(&bob),
            Some(json!({ "epithet": "the Tidy" })),
        )
        .await;
    assert_eq!(
        (status, res["error"]["code"].as_str()),
        (StatusCode::CONFLICT, Some("level_too_low"))
    );
    let (status, me) = api
        .call(
            Method::PATCH,
            "/api/v1/me",
            Some(&bob),
            Some(json!({ "avatar_icon": "🦊" })),
        )
        .await;
    assert_eq!(
        (status, me["avatar_icon"].clone()),
        (StatusCode::OK, json!("🦊"))
    );

    // Profile and deeds of another member.
    let (status, profile) = api
        .get(&format!("/api/v1/party/members/{alice_id}/profile"), &bob)
        .await;
    assert_eq!(status, StatusCode::OK, "{profile}");
    assert_eq!(profile["stats"]["quests_completed"], 2);
    assert_eq!(profile["stats"]["current_day_streak"], 1);
    assert_eq!(profile["badges"][0]["key"], "first_quest");
    assert!(profile["description"].as_str().unwrap().contains("alice"));
    let (_, deeds) = api
        .get(
            &format!("/api/v1/party/members/{bob_id}/deeds?limit=1"),
            &alice,
        )
        .await;
    assert_eq!(deeds["items"][0]["reason"], "helped");
    assert!(deeds["next_cursor"].is_null());
    let (_, stats) = api.get("/api/v1/party/stats?days=7", &alice).await;
    assert_eq!(stats["members"][0]["xp"], 61, "40 + 21 with the combo");

    // Avatars: a photo stays a photo without an image model, and only the party sees it.
    let png = tiny_png();
    let (status, res) = api.upload_avatar(&bob, png.clone(), "image/jpeg").await;
    assert_eq!(status, StatusCode::BAD_REQUEST, "{res}");
    let (status, me) = api.upload_avatar(&bob, png, "image/png").await;
    assert_eq!(
        (status, me["avatar_status"].clone()),
        (StatusCode::OK, json!("photo")),
        "{me}"
    );
    let (status, _) = api
        .call(
            Method::GET,
            &format!("/api/v1/users/{bob_id}/avatar"),
            Some(&alice),
            None,
        )
        .await;
    assert_eq!(status, StatusCode::OK);
}

#[tokio::test]
async fn boss_shop_pets_swaps_and_curses() {
    let api = Api::new().await;
    let ((alice, alice_id), (bob, bob_id)) = api.party_of_two().await;
    let (_, boss) = api.get("/api/v1/party/boss", &alice).await;
    assert_eq!(
        (boss["hp"].clone(), boss["damage"].clone()),
        (json!(300), json!(0)),
        "{boss}"
    );
    assert!(boss["name"].is_string());

    // A quest with a helper hits the boss for both awards.
    let epic = api
        .quest(
            &alice,
            json!({ "title": "Clean the attic", "difficulty": "epic" }),
        )
        .await;
    // 175 for alice and 87 for bob hit the boss for 262; a medium quest finishes it.
    api.complete(&alice, &epic, json!({ "helper_ids": [bob_id] }))
        .await;
    let (_, boss) = api.get("/api/v1/party/boss", &bob).await;
    assert_eq!(boss["damage"], 262);
    let medium = api
        .quest(
            &bob,
            json!({ "title": "Sort the mail", "difficulty": "medium" }),
        )
        .await;
    api.complete(&bob, &medium, json!({})).await;
    let (_, boss) = api.get("/api/v1/party/boss", &bob).await;
    assert_eq!(boss["damage"], 300);
    assert!(boss["defeated_at"].is_string(), "{boss}");
    let (_, me) = api.get("/api/v1/me", &bob).await;
    let reward = boss["reward"].as_i64().unwrap();
    assert!(me["gold"].as_i64().unwrap() >= 87 + 40 + reward);
    let (_, feed) = api.get("/api/v1/feed?limit=10", &bob).await;
    assert!(
        feed["items"]
            .as_array()
            .unwrap()
            .iter()
            .any(|a| a["type"] == "boss_defeated")
    );

    // Shop, showcase, pets, shields.
    let (_, catalog) = api.call(Method::GET, "/api/v1/items", None, None).await;
    assert_eq!(catalog["items"].as_array().unwrap().len(), 20);
    let (status, _) = api
        .post("/api/v1/me/items/crown/buy", Some(&bob), json!({}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api
        .post("/api/v1/me/items/tea_mug/buy", Some(&bob), json!({}))
        .await;
    assert_eq!(status, StatusCode::OK);
    let (status, _) = api
        .post("/api/v1/me/items/tea_mug/buy", Some(&bob), json!({}))
        .await;
    assert_eq!(status, StatusCode::CONFLICT);
    let (status, _) = api
        .call(
            Method::PATCH,
            "/api/v1/me/items/tea_mug",
            Some(&bob),
            Some(json!({ "displayed": true })),
        )
        .await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, me) = api
        .call(
            Method::PUT,
            "/api/v1/me/pet",
            Some(&bob),
            Some(json!({ "species": "owl", "name": "Hoot" })),
        )
        .await;
    assert_eq!(
        (status, me["pet"]["stage"].clone()),
        (StatusCode::OK, json!("baby")),
        "{me}"
    );
    // Renaming keeps the species; a fox before shopping is not an option.
    for (species, expected) in [("owl", StatusCode::OK), ("fox", StatusCode::CONFLICT)] {
        let (status, _) = api
            .call(
                Method::PUT,
                "/api/v1/me/pet",
                Some(&bob),
                Some(json!({ "species": species, "name": "Hooty" })),
            )
            .await;
        assert_eq!(status, expected, "{species}");
    }
    let (status, _) = api.post("/api/v1/me/pet/feed", Some(&bob), json!({})).await;
    assert_eq!(status, StatusCode::OK);
    let (status, me) = api
        .post("/api/v1/me/shields", Some(&alice), json!({}))
        .await;
    assert_eq!(
        (status, me["shields"]["held"].clone()),
        (StatusCode::OK, json!(1)),
        "{me}"
    );
    let (_, profile) = api
        .get(&format!("/api/v1/party/members/{bob_id}/profile"), &alice)
        .await;
    assert_eq!(profile["member"]["pet"]["mood"], "happy", "{profile}");
    assert_eq!(profile["items"][0]["displayed"], true);

    // Swaps hand quests over in both directions.
    let mine = api
        .quest(
            &alice,
            json!({ "title": "Laundry", "difficulty": "easy", "assignee_id": alice_id }),
        )
        .await;
    let theirs = api
        .quest(
            &alice,
            json!({ "title": "Groceries", "difficulty": "easy", "assignee_id": bob_id }),
        )
        .await;
    let (status, swap) = api
        .post(
            "/api/v1/party/swaps",
            Some(&alice),
            json!({ "to_user_id": bob_id, "give_quest_id": mine["id"], "take_quest_id": theirs["id"] }),
        )
        .await;
    assert_eq!(status, StatusCode::CREATED, "{swap}");
    let (_, open) = api.get("/api/v1/party/swaps", &bob).await;
    assert_eq!(open["items"].as_array().unwrap().len(), 1);
    let accept = format!(
        "/api/v1/party/swaps/{}/accept",
        swap["id"].as_str().unwrap()
    );
    let (status, _) = api.post(&accept, Some(&alice), json!({})).await;
    assert_eq!(status, StatusCode::FORBIDDEN);
    let (status, swap) = api.post(&accept, Some(&bob), json!({})).await;
    assert_eq!(
        (status, swap["status"].clone()),
        (StatusCode::OK, json!("accepted"))
    );
    let (_, laundry) = api
        .get(
            &format!("/api/v1/quests/{}", mine["id"].as_str().unwrap()),
            &bob,
        )
        .await;
    assert_eq!(laundry["assignee_id"], bob_id.as_str());

    // Unclaimed quests are cursed three days past their due date (or creation) and pay half again
    // as much, except to their creator.
    let later = jiff::Timestamp::now() + jiff::SignedDuration::from_hours(24 * 4);
    let open_quest = api
        .quest(
            &bob,
            json!({ "title": "Fix the shelf", "difficulty": "medium" }),
        )
        .await;
    let due = api
        .quest(
            &bob,
            json!({ "title": "Paint the fence", "difficulty": "medium", "due_date": local_day(3) }),
        )
        .await;
    assert!(
        questhold_server::play::curse_due(&api.state, later)
            .await
            .unwrap()
            >= 1
    );
    let cursed = api.settled(&bob, open_quest["id"].as_str().unwrap()).await;
    assert!(cursed["cursed_at"].is_string());
    assert_eq!(cursed["xp_award"], 60);
    let (_, due) = api
        .get(
            &format!("/api/v1/quests/{}", due["id"].as_str().unwrap()),
            &bob,
        )
        .await;
    assert!(due["cursed_at"].is_null(), "{due}");
    let done = api
        .complete(&alice, &cursed, json!({ "helper_ids": [bob_id] }))
        .await;
    let amounts: Vec<_> = done["awards"]
        .as_array()
        .unwrap()
        .iter()
        .map(|a| a["amount"].clone())
        .collect();
    // Alice gets 60 and her combo's 5 %; bob helps with his own cursed quest: half of 40, not of 60.
    assert_eq!(amounts, [json!(63), json!(20)], "{done}");
}
