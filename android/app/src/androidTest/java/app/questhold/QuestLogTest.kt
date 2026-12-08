// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import androidx.compose.material3.MaterialTheme
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.test.assertIsDisplayed
import androidx.compose.ui.test.junit4.createComposeRule
import androidx.compose.ui.test.onNodeWithText
import androidx.compose.ui.test.performClick
import androidx.test.ext.junit.runners.AndroidJUnit4
import androidx.test.platform.app.InstrumentationRegistry
import app.questhold.data.Quest
import app.questhold.data.QuestItem
import app.questhold.data.Story
import app.questhold.ui.quests.QuestLogContent
import app.questhold.ui.quests.QuestLogState
import org.junit.Assert.assertEquals
import org.junit.Rule
import org.junit.Test
import org.junit.runner.RunWith

private fun quest(
    id: String,
    status: String,
) = Quest(
    id = id,
    title = "Chore $id",
    description = null,
    difficulty = "easy",
    xpReward = 20,
    assigneeId = null,
    acceptedBy = null,
    dueDate = null,
    dueTime = null,
    dueAt = null,
    status = status,
    storyStatus = "ready",
    story = Story("Saga $id", "Once upon a time."),
    recurrence = null,
    completion = null,
)

/** Core flow of the quest log: see open quests, switch to completed ones, open a quest, start a new one. */
@RunWith(AndroidJUnit4::class)
class QuestLogTest {
    @get:Rule
    val rule = createComposeRule()

    private fun text(id: Int) = InstrumentationRegistry.getInstrumentation().targetContext.getString(id)

    @Test
    fun browsesAndOpensQuests() {
        val open = listOf(QuestItem(quest("a", "open"), pendingSync = false))
        val done = listOf(QuestItem(quest("b", "completed"), pendingSync = true))
        var opened: String? = null
        var created = false
        rule.setContent {
            var state by remember { mutableStateOf(QuestLogState(items = open)) }
            MaterialTheme {
                QuestLogContent(
                    state = state,
                    onFilter = { change ->
                        val filter = change(state.filter)
                        state = state.copy(filter = filter, items = if (filter.done) done else open)
                    },
                    onRefresh = {},
                    onOpen = { opened = it },
                    onNew = { created = true },
                )
            }
        }
        rule.onNodeWithText("Saga a").assertIsDisplayed()
        rule.onNodeWithText(text(R.string.quests_done)).performClick()
        rule.onNodeWithText("Saga b").assertIsDisplayed()
        rule.onNodeWithText(text(R.string.quest_pending_sync)).assertIsDisplayed()
        rule.onNodeWithText("Saga b").performClick()
        assertEquals("b", opened)
        rule.onNodeWithText(text(R.string.quest_new)).performClick()
        assertEquals(true, created)
    }
}
