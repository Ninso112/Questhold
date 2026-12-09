// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Activity
import app.questhold.data.Adventure
import app.questhold.data.Completion
import app.questhold.data.json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test

/** The client reads the server's adventure answers (ADR 0017) as the API test shapes them. */
class AdventureTest {
    @Test
    fun adventureIsRead() {
        val adventure =
            json.decodeFromString<Adventure>(
                """
                {"season":{"key":"2026-winter","name":"winter","starts":"2026-12-01","ends":"2027-02-28","xp":52,
                  "tiers":[{"tier":"bronze","xp":600,"reward":50,"reached":false}]},
                 "campaign":[{"chapter":1,"title":"The Lost Spoon","text":"…","goal":800,"progress":52,
                  "completed_at":null,"texts_pending":false}],
                 "orders":[{"key":"hard","target":4,"progress":1,"reward":60,"done_at":null}],
                 "buildings":[{"key":"library","level":1,"max_level":5,"funds":100,"next_cost":1000}],
                 "event":{"kind":"golden_hour","starts_at":"2026-12-09T10:00:00Z","ends_at":"2026-12-09T11:00:00Z"},
                 "duels":[{"id":"d","challenger_id":"a","opponent_id":"b","stake":100,"days":1,"status":"ended",
                  "starts_at":"x","ends_at":"y","challenger_xp":30,"opponent_xp":0,"winner_id":"a"}]}
                """,
            )
        assertEquals(800, adventure.campaign[0].goal)
        assertEquals(1000, adventure.buildings[0].nextCost)
        assertEquals("golden_hour", adventure.event?.kind)
        assertEquals("a", adventure.duels[0].winnerId)
    }

    @Test
    fun bonusesAndReactionsAreRead() {
        val completion =
            json.decodeFromString<Completion>(
                """{"quest_id":"q","completed_by":"a","completed_at":"t","awards":[],
                   "bonuses":[{"source":"golden_hour","xp_pct":0,"gold_pct":100}]}""",
            )
        assertEquals(100, completion.bonuses[0].goldPct)
        val activity =
            json.decodeFromString<Activity>(
                """{"id":"1","type":"thanks","actor_id":"a","quest_id":null,"data":{},"created_at":"t",
                   "reactions":[{"user_id":"b","emoji":"🔥","tip":10}]}""",
            )
        assertEquals(10, activity.reactions[0].tip)
        assertNull(json.decodeFromString<Adventure>(MINIMAL).event)
    }

    private companion object {
        const val MINIMAL =
            """{"season":{"key":"k","name":"spring","starts":"s","ends":"e","xp":0,"tiers":[]},
               "campaign":[],"orders":[],"buildings":[],"event":null,"duels":[]}"""
    }
}
