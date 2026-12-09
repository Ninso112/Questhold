// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Activity
import app.questhold.data.Chronicle
import app.questhold.data.Me
import app.questhold.data.NotificationSettings
import app.questhold.data.Quest
import app.questhold.data.json
import app.questhold.notify.Event
import app.questhold.notify.NotifyState
import app.questhold.notify.detect
import kotlinx.serialization.json.JsonObject
import org.junit.Assert.assertEquals
import org.junit.Test

private val me = Me(userId = "me", username = "me", displayName = "Me", locale = "en", level = 1, partyId = "p")

private fun quest(
    id: String,
    assignee: String? = null,
    by: String = "bob",
    series: String? = null,
) = json.decodeFromString<Quest>(
    """{"id":"$id","title":"T","description":null,"difficulty":"easy","xp_reward":20,
    |"assignee_id":${assignee?.let { "\"$it\"" }},"accepted_by":null,"due_date":null,"due_time":null,"due_at":null,
    |"status":"open","story_status":"ready","story":null,"series_id":${series?.let { "\"$it\"" }},"recurrence":null,
    |"completion":null,"created_by":"$by","created_at":"2026-12-01T10:00:00Z","updated_at":"2026-12-01T10:00:00Z"}
    """.trimMargin(),
)

private fun activity(
    id: String,
    type: String,
    actor: String,
    quest: String,
    at: String,
) = Activity(id, type, actor, quest, JsonObject(emptyMap()), at)

class NotifyTest {
    private val baseline =
        NotifyState(feedSeen = "2026-12-08T10:00:00Z", chronicleSeen = "2026-12-07", initialized = true)

    @Test
    fun firstCheckOnlySetsTheBaseline() {
        val (events, state) =
            detect(me, NotifyState(), listOf(quest("q1")), emptyList(), listOf(Chronicle("2026-12-07", "x")))
        assertEquals(emptyList<Event>(), events)
        assertEquals(setOf("q1"), state.mine)
        assertEquals("2026-12-07", state.chronicleSeen)
    }

    @Test
    fun reportsWhatIsNewForMe() {
        val open =
            listOf(
                quest("mine", assignee = "me"),
                quest("everyone"),
                quest("alice", assignee = "alice"),
                quest("own", by = "me"),
                quest("next", series = "s"),
            )
        val feed =
            listOf(
                activity("old", "quest_completed", "bob", "q0", "2026-12-08T09:00:00Z"),
                activity("a1", "quest_completed", "bob", "q1", "2026-12-08T11:00:00Z"),
                activity("a2", "level_up", "bob", "q1", "2026-12-08T11:00:01Z"),
                // My level-up as Bob's helper is news; after my own completion it is not.
                activity("a3", "level_up", "me", "q1", "2026-12-08T11:00:02Z"),
                activity("a4", "quest_completed", "me", "q2", "2026-12-08T12:00:00Z"),
                activity("a5", "level_up", "me", "q2", "2026-12-08T12:00:01Z"),
            )
        val (events, state) =
            detect(
                me,
                baseline.copy(series = setOf("s")),
                open,
                feed,
                listOf(Chronicle("2026-12-08", "y"), Chronicle("2026-12-07", "x")),
            )
        assertEquals(
            listOf("quest mine", "quest everyone", "a1", "a2", "a3", "day 2026-12-08"),
            events.map {
                when (it) {
                    is Event.Assigned -> "quest " + it.quest.id
                    is Event.Completed -> it.activity.id
                    is Event.LevelUp -> it.activity.id
                    is Event.Party -> "party " + it.activity.id
                    is Event.ChronicleWritten -> "day " + it.chronicle.day
                }
            },
        )
        assertEquals("2026-12-08T12:00:01Z", state.feedSeen)

        // Nothing is told twice, and switched-off types stay silent.
        assertEquals(emptyList<Event>(), detect(me, state, open, feed, emptyList()).first)
        val quiet = me.copy(notifications = NotificationSettings(questAssigned = false, chronicle = false))
        assertEquals(
            emptyList<Event>(),
            detect(quiet, baseline, open, emptyList(), listOf(Chronicle("2026-12-08", "y"))).first,
        )
    }
}
