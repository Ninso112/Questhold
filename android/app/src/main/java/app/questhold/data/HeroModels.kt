// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

@Serializable
data class Badge(
    val key: String,
    @SerialName("earned_at") val earnedAt: String,
)

@Serializable
data class FavoriteChore(
    val title: String,
    val count: Int,
)

@Serializable
data class HeroStats(
    @SerialName("quests_completed") val questsCompleted: Int,
    @SerialName("quests_helped") val questsHelped: Int,
    @SerialName("current_day_streak") val currentDayStreak: Int,
    @SerialName("best_day_streak") val bestDayStreak: Int,
    @SerialName("favorite_chores") val favoriteChores: List<FavoriteChore> = emptyList(),
)

@Serializable
data class OwnedItem(
    val key: String,
    val displayed: Boolean,
    @SerialName("obtained_at") val obtainedAt: String,
)

@Serializable
data class HeroProfile(
    val member: Member,
    @SerialName("class") val heroClass: String,
    val stats: HeroStats,
    val badges: List<Badge>,
    val items: List<OwnedItem>,
    val description: String?,
    @SerialName("description_pending") val descriptionPending: Boolean,
)

@Serializable
data class Deed(
    @SerialName("quest_id") val questId: String,
    val title: String,
    @SerialName("story_title") val storyTitle: String?,
    val difficulty: String,
    val xp: Int,
    val reason: String,
    @SerialName("completed_at") val completedAt: String,
)

@Serializable
data class MemberStats(
    @SerialName("user_id") val userId: String,
    val xp: Int,
    @SerialName("quests_completed") val questsCompleted: Int,
    @SerialName("quests_helped") val questsHelped: Int,
)

@Serializable
data class PartyStats(
    val days: Int,
    val members: List<MemberStats>,
)

@Serializable
data class Item(
    val key: String,
    val emoji: String,
    val rarity: String,
    val price: Int?,
    val name: String,
    val description: String,
)

@Serializable
data class ItemCatalog(
    val items: List<Item>,
    val consumables: List<Consumable> = emptyList(),
)

@Serializable
data class Consumable(
    val key: String,
    val emoji: String,
    val price: Int,
    val name: String,
    val description: String,
)

@Serializable
data class Prize(
    val kind: String,
    val amount: Int = 0,
    val key: String? = null,
)

@Serializable
data class Spin(
    val prize: Prize,
    val me: Me,
)
