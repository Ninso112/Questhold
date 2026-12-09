// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class Story(
    val title: String,
    val text: String,
    @SerialName("completion_text") val completionText: String? = null,
)

@Serializable
data class Recurrence(
    val rrule: String,
    val streak: Int = 0,
    @SerialName("best_streak") val bestStreak: Int = 0,
)

@Serializable
data class XpAward(
    @SerialName("user_id") val userId: String,
    val reason: String,
    val amount: Int,
    val gold: Int = 0,
    @SerialName("level_before") val levelBefore: Int,
    @SerialName("level_after") val levelAfter: Int,
)

@Serializable
data class Completion(
    @SerialName("quest_id") val questId: String,
    @SerialName("completed_by") val completedBy: String?,
    @SerialName("completed_at") val completedAt: String,
    val awards: List<XpAward>,
    val bounty: Int = 0,
    /** Bonus sources of the completer's share; only in the answer that completed the quest. */
    val bonuses: List<Bonus> = emptyList(),
)

@Serializable
data class Bonus(
    val source: String,
    @SerialName("xp_pct") val xpPct: Int,
    @SerialName("gold_pct") val goldPct: Int,
)

@Serializable
data class Stake(
    @SerialName("user_id") val userId: String,
    val amount: Int,
)

@Serializable
data class Bounty(
    val total: Int = 0,
    val stakes: List<Stake> = emptyList(),
)

@Serializable
data class Quest(
    val id: String,
    val title: String,
    val description: String?,
    val difficulty: String,
    @SerialName("xp_reward") val xpReward: Int,
    @SerialName("assignee_id") val assigneeId: String?,
    @SerialName("accepted_by") val acceptedBy: String?,
    @SerialName("due_date") val dueDate: String?,
    @SerialName("due_time") val dueTime: String?,
    @SerialName("due_at") val dueAt: String?,
    val status: String,
    @SerialName("story_status") val storyStatus: String,
    val story: Story?,
    val recurrence: Recurrence?,
    val completion: Completion?,
    @SerialName("series_id") val seriesId: String? = null,
    @SerialName("created_by") val createdBy: String? = null,
    @SerialName("xp_award") val xpAward: Int = xpReward,
    @SerialName("cursed_at") val cursedAt: String? = null,
    val category: String = "other",
    @SerialName("style_preset") val stylePreset: String? = null,
    val bounty: Bounty = Bounty(),
    @SerialName("room_id") val roomId: String? = null,
    @SerialName("blocked_by") val blockedBy: String? = null,
    val window: TimeWindow? = null,
    @SerialName("in_window") val inWindow: Boolean = true,
    val steps: List<Step> = emptyList(),
    val photo: QuestPhoto? = null,
) {
    val isOpen get() = status == "open"

    /** The story title once it is written, else the chore itself. */
    val displayTitle get() = story?.title ?: title
}

@Serializable
data class RecurrenceInput(
    val rrule: String,
)

/** Every editable field; sent in full for create and update (nulls clear a field). */
@Serializable
data class QuestDraft(
    val title: String,
    val description: String?,
    val difficulty: String,
    @SerialName("assignee_id") val assigneeId: String?,
    @SerialName("due_date") val dueDate: String?,
    @SerialName("due_time") val dueTime: String?,
    val recurrence: RecurrenceInput?,
    @SerialName("style_preset") val stylePreset: String? = null,
    @SerialName("room_id") val roomId: String? = null,
    @SerialName("blocked_by") val blockedBy: String? = null,
    val window: TimeWindow? = null,
    /** `null` leaves the steps as they are (they cannot change once one is checked). */
    val steps: List<String>? = null,
)

/** Shown from [start] to [end] (HH:MM, party time) on ISO [days] (1 = Monday). */
@Serializable
data class TimeWindow(
    val start: String,
    val end: String,
    val days: List<Int>,
)

@Serializable
data class Step(
    val id: String,
    val title: String,
    @SerialName("done_by") val doneBy: String? = null,
    @SerialName("done_at") val doneAt: String? = null,
)

@Serializable
data class StepCheck(
    val done: Boolean,
)

@Serializable
data class QuestPhoto(
    @SerialName("user_id") val userId: String? = null,
    @SerialName("created_at") val createdAt: String,
)

@Serializable
data class Room(
    val id: String,
    val name: String,
    val emoji: String,
    @SerialName("last_done_at") val lastDoneAt: String? = null,
    val state: String = "tidy",
)

@Serializable
data class RoomInput(
    val name: String,
    val emoji: String,
)

@Serializable
data class Template(
    val id: String,
    val title: String,
    val description: String? = null,
    val difficulty: String,
    @SerialName("room_id") val roomId: String? = null,
    val steps: List<String> = emptyList(),
)

@Serializable
data class TemplateInput(
    val title: String,
    val description: String?,
    val difficulty: String,
    @SerialName("room_id") val roomId: String?,
    val steps: List<String>,
)

@Serializable
data class MaintenanceTask(
    val key: String,
    val emoji: String,
    val title: String,
    val description: String,
    val difficulty: String,
    val rrule: String,
)

@Serializable
data class ShoppingItem(
    val id: String,
    val name: String,
    @SerialName("added_by") val addedBy: String? = null,
    @SerialName("checked_by") val checkedBy: String? = null,
    @SerialName("checked_at") val checkedAt: String? = null,
)

@Serializable
data class ShoppingInput(
    val name: String,
)

@Serializable
data class ShoppingCheck(
    val checked: Boolean,
)

@Serializable
data class Rest(
    val from: String,
    val until: String,
)

@Serializable
data class CompleteRequest(
    @SerialName("helper_ids") val helperIds: List<String>,
)
