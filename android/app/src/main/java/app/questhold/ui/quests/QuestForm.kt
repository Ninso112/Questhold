// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import app.questhold.R
import app.questhold.data.Quest
import app.questhold.data.QuestDraft
import app.questhold.data.RecurrenceInput
import app.questhold.data.TimeWindow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.time.LocalDate
import java.time.LocalTime

const val MAX_TITLE = 120
const val MAX_DESCRIPTION = 1000
const val MAX_STEPS = 20

/** A time window being edited: shown from [start] to [end] on [days]. */
data class QuestWindow(
    val start: LocalTime = LocalTime.of(DEFAULT_WINDOW_START, 0),
    val end: LocalTime = LocalTime.of(DEFAULT_WINDOW_END, 0),
    val days: Set<DayOfWeek> = DayOfWeek.entries.toSet(),
) {
    fun toWindow() = TimeWindow(start.toString(), end.toString(), days.map { it.value }.sorted())

    companion object {
        fun of(window: TimeWindow) =
            QuestWindow(
                LocalTime.parse(window.start),
                LocalTime.parse(window.end),
                window.days.map(DayOfWeek::of).toSet(),
            )
    }
}

private const val DEFAULT_WINDOW_START = 6
private const val DEFAULT_WINDOW_END = 12

/** What a new quest starts from: a template or a maintenance task. */
@Serializable
data class Prefill(
    val title: String,
    val description: String? = null,
    val difficulty: String = "medium",
    val roomId: String? = null,
    val steps: List<String> = emptyList(),
    val rrule: String? = null,
)

data class QuestForm(
    val title: String = "",
    val description: String = "",
    val difficulty: String = "medium",
    val assigneeId: String? = null,
    val dueDate: LocalDate? = null,
    val dueTime: LocalTime? = null,
    val repeat: RepeatRule? = null,
    /** A story style of its own (unlocked by level); null follows the party's. */
    val stylePreset: String? = null,
    val roomId: String? = null,
    val blockedBy: String? = null,
    val window: QuestWindow? = null,
    val steps: List<String> = emptyList(),
    /** A step is checked: the steps stay as they are. */
    val stepsLocked: Boolean = false,
) {
    /** The first problem with the form, or null when it can be sent. */
    fun validate(): Int? =
        when {
            title.isBlank() || title.trim().length > MAX_TITLE -> R.string.quest_title_invalid
            description.trim().length > MAX_DESCRIPTION -> R.string.quest_description_too_long
            repeat != null && dueDate == null -> R.string.quest_repeat_needs_date
            repeat != null && repeat.interval !in 1..RepeatRule.MAX_INTERVAL -> R.string.quest_interval_invalid
            !stepsValid() -> R.string.quest_steps_invalid
            window != null && (window.days.isEmpty() || window.start == window.end) -> R.string.quest_window_invalid
            else -> null
        }

    private fun stepsValid() = steps.size <= MAX_STEPS && steps.all { it.isNotBlank() && it.trim().length <= MAX_TITLE }

    fun toDraft() =
        QuestDraft(
            title = title.trim(),
            description = description.trim().ifEmpty { null },
            difficulty = difficulty,
            assigneeId = assigneeId,
            dueDate = dueDate?.toString(),
            dueTime = dueTime?.takeIf { dueDate != null }?.toString(),
            recurrence = repeat?.let { RecurrenceInput(it.toRrule()) },
            stylePreset = stylePreset,
            roomId = roomId,
            blockedBy = blockedBy,
            window = window?.toWindow(),
            steps = if (stepsLocked) null else steps.map(String::trim),
        )

    companion object {
        fun of(quest: Quest) =
            QuestForm(
                title = quest.title,
                description = quest.description.orEmpty(),
                difficulty = quest.difficulty,
                assigneeId = quest.assigneeId,
                dueDate = quest.dueDate?.let(LocalDate::parse),
                dueTime = quest.dueTime?.let(LocalTime::parse),
                repeat = quest.recurrence?.let { RepeatRule.parse(it.rrule) },
                stylePreset = quest.stylePreset,
                roomId = quest.roomId,
                blockedBy = quest.blockedBy,
                window = quest.window?.let(QuestWindow::of),
                steps = quest.steps.map { it.title },
                stepsLocked = quest.steps.any { it.doneAt != null },
            )

        fun of(prefill: Prefill) =
            QuestForm(
                title = prefill.title,
                description = prefill.description.orEmpty(),
                difficulty = prefill.difficulty,
                roomId = prefill.roomId,
                steps = prefill.steps,
                repeat = prefill.rrule?.let(RepeatRule::parse),
                dueDate = prefill.rrule?.let { LocalDate.now() },
            )
    }
}
