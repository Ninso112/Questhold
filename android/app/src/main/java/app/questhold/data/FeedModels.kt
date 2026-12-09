// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonObject

@Serializable
data class Activity(
    val id: String,
    val type: String,
    @SerialName("actor_id") val actorId: String?,
    @SerialName("quest_id") val questId: String?,
    val data: JsonObject,
    @SerialName("created_at") val createdAt: String,
    val reactions: List<Reaction> = emptyList(),
)

@Serializable
data class Reaction(
    @SerialName("user_id") val userId: String,
    val emoji: String,
    val tip: Int = 0,
)

@Serializable
data class ReactionInput(
    val emoji: String,
    val tip: Int,
)

@Serializable
data class ThanksInput(
    val to: String,
    val emoji: String,
    val message: String,
    @SerialName("quest_id") val questId: String? = null,
)

@Serializable
data class Chronicle(
    val day: String,
    val text: String,
    /** `day`, or `week` for a Sunday's review of the week. */
    val kind: String = "day",
) {
    val key get() = "$kind-$day"

    /** Order of entries: a Sunday's week review comes after that day's entry. */
    val sortKey get() = if (kind == "week") day + "w" else day
}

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
data class Retell(
    val queued: Int,
)
