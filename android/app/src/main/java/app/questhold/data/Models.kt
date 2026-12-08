// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

@Serializable
data class Meta(
    @SerialName("api_version") val apiVersion: String,
    @SerialName("min_app_version_code") val minAppVersionCode: Int,
    val registration: String,
    @SerialName("setup_required") val setupRequired: Boolean,
    @SerialName("push_providers") val pushProviders: List<String> = emptyList(),
)

@Serializable
data class LoginRequest(
    val login: String,
    val password: String,
)

@Serializable
data class RegisterRequest(
    val username: String,
    val password: String,
    @SerialName("display_name") val displayName: String,
    val locale: String,
    val email: String? = null,
    @SerialName("invite_code") val inviteCode: String? = null,
    @SerialName("setup_code") val setupCode: String? = null,
)

@Serializable
data class RefreshRequest(
    @SerialName("refresh_token") val refreshToken: String,
)

@Serializable
data class AuthResponse(
    @SerialName("access_token") val accessToken: String,
    @SerialName("refresh_token") val refreshToken: String,
    val user: Me,
)

/** A character: level, title and XP progress are computed by the server. */
interface Character {
    val userId: String
    val displayName: String
    val avatarIcon: String?
    val level: Int
    val titleKey: String
    val xp: Int
    val levelXpStart: Int
    val levelXpNext: Int
}

@Serializable
data class Me(
    @SerialName("user_id") override val userId: String,
    val username: String,
    @SerialName("display_name") override val displayName: String,
    val locale: String,
    override val level: Int,
    @SerialName("avatar_icon") override val avatarIcon: String? = null,
    @SerialName("title_key") override val titleKey: String = "novice",
    override val xp: Int = 0,
    @SerialName("level_xp_start") override val levelXpStart: Int = 0,
    @SerialName("level_xp_next") override val levelXpNext: Int = 1,
    @SerialName("party_id") val partyId: String? = null,
    @SerialName("party_role") val partyRole: String? = null,
    val notifications: NotificationSettings = NotificationSettings(),
) : Character

/** Which notifications the user wants; stored on the server, so pushes respect them too. */
@Serializable
data class NotificationSettings(
    @SerialName("quest_assigned") val questAssigned: Boolean = true,
    @SerialName("quest_completed") val questCompleted: Boolean = true,
    @SerialName("level_up") val levelUp: Boolean = true,
    val chronicle: Boolean = true,
    val reminders: Boolean = true,
)

@Serializable
data class DeviceRegistration(
    val platform: String,
    val token: String,
)

@Serializable
data class Device(
    val id: String,
)

@Serializable
data class Member(
    @SerialName("user_id") override val userId: String,
    val username: String,
    @SerialName("display_name") override val displayName: String,
    override val level: Int,
    @SerialName("avatar_icon") override val avatarIcon: String? = null,
    @SerialName("title_key") override val titleKey: String,
    override val xp: Int,
    @SerialName("level_xp_start") override val levelXpStart: Int,
    @SerialName("level_xp_next") override val levelXpNext: Int,
    @SerialName("party_role") val partyRole: String,
) : Character

@Serializable
data class ChronicleSettings(
    val time: String,
    @SerialName("when_empty") val whenEmpty: String,
)

@Serializable
data class Party(
    val id: String,
    val name: String,
    @SerialName("time_zone") val timeZone: String,
    val chronicle: ChronicleSettings,
    val members: List<Member>,
)

@Serializable
data class PartyCreate(
    val name: String,
    @SerialName("time_zone") val timeZone: String,
)

@Serializable
data class JoinRequest(
    @SerialName("invite_code") val inviteCode: String,
)

@Serializable
data class Invite(
    val code: String,
    @SerialName("expires_at") val expiresAt: String,
)

@Serializable
data class Page<T>(
    val items: List<T>,
    @SerialName("next_cursor") val nextCursor: String? = null,
)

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
    @SerialName("level_before") val levelBefore: Int,
    @SerialName("level_after") val levelAfter: Int,
)

@Serializable
data class Completion(
    @SerialName("quest_id") val questId: String,
    @SerialName("completed_by") val completedBy: String?,
    @SerialName("completed_at") val completedAt: String,
    val awards: List<XpAward>,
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
)

@Serializable
data class CompleteRequest(
    @SerialName("helper_ids") val helperIds: List<String>,
)

@Serializable
data class Activity(
    val id: String,
    val type: String,
    @SerialName("actor_id") val actorId: String?,
    @SerialName("quest_id") val questId: String?,
    val data: JsonObject,
    @SerialName("created_at") val createdAt: String,
)

@Serializable
data class Chronicle(
    val day: String,
    val text: String,
)

@Serializable
data class StylePreset(
    val id: String,
    val name: String,
    val description: String,
)

@Serializable
data class StylePresets(
    val items: List<StylePreset>,
)

@Serializable
data class PartyStyle(
    @SerialName("preset_id") val presetId: String,
    @SerialName("custom_instructions") val customInstructions: String?,
    @SerialName("custom_mode") val customMode: String?,
    val inherited: Boolean,
)

@Serializable
data class StyleInput(
    @SerialName("preset_id") val presetId: String,
    @SerialName("custom_instructions") val customInstructions: String?,
    @SerialName("custom_mode") val customMode: String,
)

@Serializable
data class StylePreviewRequest(
    val style: StyleInput?,
)

@Serializable
data class StoryPreview(
    val story: Story,
    @SerialName("xp_reward") val xpReward: Int,
)

@Serializable
data class ChroniclePreview(
    val text: String,
)

@Serializable
data class ErrorBody(
    val error: ErrorDetail,
)

@Serializable
data class ErrorDetail(
    val code: String,
    val message: String,
)

@Serializable
data class Retell(
    val queued: Int,
)
