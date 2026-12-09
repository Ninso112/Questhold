// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Activity
import app.questhold.data.Chronicle
import app.questhold.data.Me
import app.questhold.data.json
import app.questhold.notify.Event
import app.questhold.notify.NotifyState
import app.questhold.notify.detect
import app.questhold.ui.hero.centerSquare
import app.questhold.ui.hero.isEmoji
import app.questhold.ui.hero.rewardInput
import app.questhold.ui.hero.sampleSize
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class GameTest {
    @Test
    fun emojiAreFreeButLettersAreNot() {
        listOf("🐉", "🧙‍♀️", "👍🏽", "🇩🇪", "1️⃣").forEach { assertTrue(it, isEmoji(it)) }
        listOf("", "a", "🐉a", "🐉 🐉", "12", "♥x").forEach { assertFalse(it, isEmoji(it)) }
    }

    @Test
    fun picturesAreCutToTheirCentre() {
        assertEquals(Triple(100, 0, 300), centerSquare(500, 300))
        assertEquals(Triple(0, 50, 200), centerSquare(200, 300))
        assertEquals(4, sampleSize(4000, 3000, 512))
        assertEquals(1, sampleSize(600, 800, 512))
    }

    @Test
    fun rewardFormIsChecked() {
        assertEquals("Ice cream", rewardInput(" Ice cream ", "50", "").second?.title)
        assertEquals(3, rewardInput("Film night", "200", "3").second?.minLevel)
        assertNull(rewardInput("", "50", "").second)
        assertNull(rewardInput("Ice cream", "0", "").second)
        assertNull(rewardInput("Ice cream", "50", "0").second)
        assertNotNull(rewardInput("Ice cream", "abc", "").first)
    }

    @Test
    fun cachedModelsWithoutNewFieldsStillDecode() {
        val me =
            json.decodeFromString<Me>(
                """{"user_id":"me","username":"me","display_name":"Me","locale":"en","level":1,"party_id":"p"}""",
            )
        assertEquals(0, me.gold)
        assertEquals("day", json.decodeFromString<Chronicle>("""{"day":"2026-12-06","text":"x"}""").kind)
    }

    @Test
    fun partyEventsReachTheRightPeople() {
        val me = Me(userId = "me", username = "me", displayName = "Me", locale = "en", level = 1, partyId = "p")
        val admin = me.copy(partyRole = "admin")

        fun activity(
            id: String,
            type: String,
            actor: String,
            data: Map<String, String> = emptyMap(),
        ) = Activity(
            id,
            type,
            actor,
            null,
            JsonObject(
                data.mapValues {
                    JsonPrimitive(it.value)
                },
            ),
            "2026-12-08T11:00:0${id.last()}Z",
        )
        val feed =
            listOf(
                activity("a1", "boss_defeated", "bob"),
                activity("a2", "quest_swapped", "bob", mapOf("with_user_id" to "me")),
                activity("a3", "quest_swapped", "bob", mapOf("with_user_id" to "alice")),
                activity("a4", "reward_redeemed", "bob"),
            )
        val state = NotifyState(feedSeen = "2026-12-08T10:00:00Z", chronicleSeen = "2026-12-06", initialized = true)
        val ids = { who: Me ->
            detect(who, state, emptyList(), feed, emptyList()).first.map { (it as Event.Party).activity.id }
        }
        assertEquals(listOf("a1", "a2"), ids(me))
        assertEquals(listOf("a1", "a2", "a4"), ids(admin))
        assertEquals(emptyList<String>(), ids(me.copy(notifications = me.notifications.copy(party = false))))
    }

    @Test
    fun theWeekReviewFollowsItsDay() {
        val day = Chronicle("2026-12-06", "day")
        val week = Chronicle("2026-12-06", "week", kind = "week")
        val state = NotifyState(feedSeen = null, chronicleSeen = "2026-12-06", initialized = true)
        val me = Me(userId = "me", username = "me", displayName = "Me", locale = "en", level = 1, partyId = "p")
        val (events, next) = detect(me, state, emptyList(), emptyList(), listOf(week, day))
        assertEquals(listOf(Event.ChronicleWritten(week)), events)
        assertEquals("2026-12-06w", next.chronicleSeen)
    }
}
