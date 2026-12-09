// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.ui.quests.Freq
import app.questhold.ui.quests.Prefill
import app.questhold.ui.quests.QuestForm
import app.questhold.ui.quests.QuestWindow
import app.questhold.ui.quests.RepeatRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalTime

class HouseholdFormTest {
    @Test
    fun stepsAndWindowsAreChecked() {
        val form = QuestForm(title = "Kitchen", steps = listOf(" Dishes ", "Floor"))
        assertNull(form.validate())
        assertEquals(listOf("Dishes", "Floor"), form.toDraft().steps)
        assertEquals(R.string.quest_steps_invalid, form.copy(steps = listOf(" ")).validate())
        assertEquals(R.string.quest_steps_invalid, form.copy(steps = List(21) { "x" }).validate())
        assertNull(form.copy(stepsLocked = true).toDraft().steps)
        val night = QuestWindow(LocalTime.of(22, 0), LocalTime.of(6, 30), setOf(DayOfWeek.FRIDAY, DayOfWeek.MONDAY))
        val window = form.copy(window = night).toDraft().window!!
        assertEquals(listOf("22:00", "06:30", "1,5"), listOf(window.start, window.end, window.days.joinToString(",")))
        assertEquals(night, QuestWindow.of(window))
        assertEquals(R.string.quest_window_invalid, form.copy(window = night.copy(days = emptySet())).validate())
    }

    @Test
    fun maintenanceStartsARepeatingQuest() {
        val form = QuestForm.of(Prefill("Descale", rrule = "FREQ=MONTHLY;INTERVAL=12"))
        assertEquals(RepeatRule(Freq.Monthly, 12), form.repeat)
        assertNull(form.validate())
    }
}
