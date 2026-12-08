// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.R
import app.questhold.ui.quests.Freq
import app.questhold.ui.quests.QuestForm
import app.questhold.ui.quests.RepeatRule
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Test
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime

class RecurrenceTest {
    @Test
    fun rulesRoundTrip() {
        val weekly = RepeatRule(Freq.Weekly, 2, setOf(DayOfWeek.THURSDAY, DayOfWeek.MONDAY))
        assertEquals("FREQ=WEEKLY;INTERVAL=2;BYDAY=MO,TH", weekly.toRrule())
        assertEquals(weekly, RepeatRule.parse(weekly.toRrule()))
        assertEquals("FREQ=DAILY", RepeatRule(Freq.Daily).toRrule())
        assertEquals(RepeatRule(Freq.Monthly), RepeatRule.parse("RRULE:FREQ=MONTHLY"))
        assertNull(RepeatRule.parse("FREQ=YEARLY"))
    }

    @Test
    fun formValidatesAndBuildsDraft() {
        val form = QuestForm(title = "  Dishes ", repeat = RepeatRule(Freq.Daily))
        assertEquals(R.string.quest_repeat_needs_date, form.validate())
        assertEquals(R.string.quest_title_invalid, QuestForm(title = " ").validate())

        val dated = form.copy(dueDate = LocalDate.of(2026, 12, 24), dueTime = LocalTime.of(18, 0))
        assertNull(dated.validate())
        val draft = dated.toDraft()
        assertEquals("Dishes", draft.title)
        assertEquals("2026-12-24", draft.dueDate)
        assertEquals("18:00", draft.dueTime)
        assertEquals("FREQ=DAILY", draft.recurrence?.rrule)
        assertNull(draft.description)
    }
}
