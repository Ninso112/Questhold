// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.MonthStats
import app.questhold.data.Quest
import app.questhold.data.json
import app.questhold.ui.stats.categoryTotals
import app.questhold.widget.widgetQuests
import org.junit.Assert.assertEquals
import org.junit.Test

private fun quest(
    id: String,
    assignee: String? = null,
    due: String? = null,
    time: String? = null,
    window: Boolean = true,
) = json.decodeFromString<Quest>(
    """{"id":"$id","title":"$id","description":null,"difficulty":"easy","xp_reward":20,
    |"assignee_id":${assignee?.let { "\"$it\"" }},"accepted_by":null,"due_date":${due?.let { "\"$it\"" }},
    |"due_time":${time?.let { "\"$it\"" }},"due_at":null,"status":"open","story_status":"ready","story":null,
    |"series_id":null,"recurrence":null,"completion":null,"created_by":"bob","in_window":$window,
    |"created_at":"2026-12-01T10:00:00Z","updated_at":"2026-12-01T10:00:00Z"}
    """.trimMargin(),
)

class ClientsTest {
    @Test
    fun widgetShowsMyNextThreeQuests() {
        val open =
            listOf(
                quest("later", due = "2026-12-20"),
                quest("bobs", assignee = "bob", due = "2026-12-01"),
                quest("undated"),
                quest("morning", assignee = "me", due = "2026-12-10", time = "08:00"),
                quest("evening", due = "2026-12-10", time = "19:00"),
                quest("hidden", due = "2026-12-02", window = false),
            )
        assertEquals(listOf("morning", "evening", "later"), widgetQuests(open, "me").map { it.id })
        assertEquals(listOf("undated"), widgetQuests(listOf(quest("undated")), "me").map { it.id })
    }

    @Test
    fun categoriesAreSummedOverMonths() {
        val months =
            listOf(
                MonthStats("2026-11", emptyList(), mapOf("kitchen" to 2, "garden" to 1)),
                MonthStats("2026-12", emptyList(), mapOf("garden" to 4)),
            )
        assertEquals(listOf("garden" to 5, "kitchen" to 2), categoryTotals(months))
    }
}
