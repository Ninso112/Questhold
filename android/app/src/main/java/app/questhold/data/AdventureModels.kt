// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class PreviousBoss(
    val week: String,
    val name: String,
    val defeated: Boolean,
)

@Serializable
data class Boss(
    val week: String,
    val name: String,
    val description: String,
    @SerialName("defeat_text") val defeatText: String,
    @SerialName("texts_pending") val textsPending: Boolean,
    val hp: Int,
    val damage: Int,
    @SerialName("defeated_at") val defeatedAt: String?,
    val reward: Int?,
    val previous: PreviousBoss? = null,
)

@Serializable
data class SwapQuest(
    @SerialName("quest_id") val questId: String,
    val title: String,
)

@Serializable
data class Swap(
    val id: String,
    @SerialName("from_user_id") val fromUserId: String,
    @SerialName("to_user_id") val toUserId: String,
    val give: SwapQuest,
    val take: SwapQuest,
    val status: String,
)

@Serializable
data class SwapOffer(
    @SerialName("to_user_id") val toUserId: String,
    @SerialName("give_quest_id") val giveQuestId: String,
    @SerialName("take_quest_id") val takeQuestId: String,
)

@Serializable
data class Adventure(
    val season: Season,
    val campaign: List<Chapter>,
    val orders: List<GuildOrder>,
    val buildings: List<Building>,
    val event: PartyEvent? = null,
    val duels: List<Duel> = emptyList(),
)

@Serializable
data class Season(
    val key: String,
    val name: String,
    val starts: String,
    val ends: String,
    val xp: Int,
    val tiers: List<SeasonTier>,
)

@Serializable
data class SeasonTier(
    val tier: String,
    val xp: Int,
    val reward: Int,
    val reached: Boolean,
)

@Serializable
data class Chapter(
    val chapter: Int,
    val title: String,
    val text: String,
    val goal: Int,
    val progress: Int,
    @SerialName("completed_at") val completedAt: String? = null,
    @SerialName("texts_pending") val textsPending: Boolean = false,
)

@Serializable
data class GuildOrder(
    val key: String,
    val target: Int,
    val progress: Int,
    val reward: Int,
    @SerialName("done_at") val doneAt: String? = null,
)

@Serializable
data class Building(
    val key: String,
    val level: Int,
    @SerialName("max_level") val maxLevel: Int,
    val funds: Int,
    @SerialName("next_cost") val nextCost: Int? = null,
)

@Serializable
data class PartyEvent(
    val kind: String,
    @SerialName("starts_at") val startsAt: String,
    @SerialName("ends_at") val endsAt: String,
)

@Serializable
data class Duel(
    val id: String,
    @SerialName("challenger_id") val challengerId: String,
    @SerialName("opponent_id") val opponentId: String,
    val stake: Int,
    val days: Int,
    val status: String,
    @SerialName("starts_at") val startsAt: String? = null,
    @SerialName("ends_at") val endsAt: String? = null,
    @SerialName("challenger_xp") val challengerXp: Int = 0,
    @SerialName("opponent_xp") val opponentXp: Int = 0,
    @SerialName("winner_id") val winnerId: String? = null,
)

@Serializable
data class DuelChallenge(
    @SerialName("opponent_id") val opponentId: String,
    val stake: Int,
    val days: Int,
)
