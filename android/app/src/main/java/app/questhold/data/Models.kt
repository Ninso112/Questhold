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
    @SerialName("avatar_portraits") val avatarPortraits: Boolean = false,
    val unlocks: Unlocks = Unlocks(),
    val prices: Prices = Prices(),
    @SerialName("pet_species") val petSpecies: List<String> = emptyList(),
)

@Serializable
data class LevelUnlock(
    val key: String,
    val level: Int,
)

/** What levels unlock; the rules live on the server. */
@Serializable
data class Unlocks(
    val frames: List<LevelUnlock> = emptyList(),
    val themes: List<LevelUnlock> = emptyList(),
    val banners: List<LevelUnlock> = emptyList(),
    @SerialName("epithet_level") val epithetLevel: Int = Int.MAX_VALUE,
    @SerialName("quest_style_level") val questStyleLevel: Int = Int.MAX_VALUE,
    @SerialName("free_shield_level") val freeShieldLevel: Int = Int.MAX_VALUE,
)

@Serializable
data class Prices(
    val shield: Int = 0,
    @SerialName("max_shields") val maxShields: Int = 0,
    @SerialName("pet_food") val petFood: Int = 0,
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
    val avatarRev: Int?
    val avatarFrame: String?
    val epithet: String?
    val gold: Int
    val pet: Pet?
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
    @SerialName("server_admin") val serverAdmin: Boolean = false,
    val notifications: NotificationSettings = NotificationSettings(),
    @SerialName("avatar_rev") override val avatarRev: Int? = null,
    @SerialName("avatar_frame") override val avatarFrame: String? = null,
    @SerialName("avatar_status") val avatarStatus: String? = null,
    override val epithet: String? = null,
    override val gold: Int = 0,
    override val pet: Pet? = null,
    val shields: Shields = Shields(),
    val rest: Rest? = null,
    val talents: List<Talent> = emptyList(),
    @SerialName("talent_points") val talentPoints: Int = 0,
    val consumables: List<OwnedConsumable> = emptyList(),
    @SerialName("wheel_ready") val wheelReady: Boolean = false,
) : Character

@Serializable
data class Talent(
    val key: String,
    val rank: Int,
    val max: Int,
)

@Serializable
data class OwnedConsumable(
    val key: String,
    val count: Int,
    val active: Boolean,
)

@Serializable
data class Shields(
    val held: Int = 0,
    @SerialName("free_available") val freeAvailable: Boolean = false,
)

@Serializable
data class Pet(
    val species: String,
    val name: String,
    val stage: String,
    /** Strength of the species' ability (0 for a baby); it works while the pet is content or happy. */
    val power: Int = 0,
    /** Only in a hero profile. */
    val mood: String? = null,
    val fed: Boolean = false,
)

/** Which notifications the user wants; stored on the server, so pushes respect them too. */
@Serializable
data class NotificationSettings(
    @SerialName("quest_assigned") val questAssigned: Boolean = true,
    @SerialName("quest_completed") val questCompleted: Boolean = true,
    @SerialName("level_up") val levelUp: Boolean = true,
    val chronicle: Boolean = true,
    val reminders: Boolean = true,
    val party: Boolean = true,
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
    @SerialName("avatar_rev") override val avatarRev: Int? = null,
    @SerialName("avatar_frame") override val avatarFrame: String? = null,
    override val epithet: String? = null,
    override val gold: Int = 0,
    override val pet: Pet? = null,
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
    val level: Int = 1,
    @SerialName("title_key") val titleKey: String = "camp",
    val xp: Int = 0,
    @SerialName("level_xp_start") val levelXpStart: Int = 0,
    @SerialName("level_xp_next") val levelXpNext: Int = 1,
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

@Serializable
data class MonthlyStats(
    val months: List<MonthStats>,
)

@Serializable
data class MonthStats(
    val month: String,
    val members: List<MonthMember>,
    val categories: Map<String, Int> = emptyMap(),
)

@Serializable
data class MonthMember(
    @SerialName("user_id") val userId: String,
    val xp: Int,
    @SerialName("quests_completed") val questsCompleted: Int,
)

@Serializable
data class LinkState(
    val active: Boolean,
    @SerialName("created_at") val createdAt: String? = null,
)

@Serializable
data class Link(
    val token: String,
    @SerialName("calendar_path") val calendarPath: String,
    @SerialName("board_path") val boardPath: String,
    @SerialName("created_at") val createdAt: String,
)

@Serializable
data class Donation(
    val amount: Int,
)

@Serializable
data class Reward(
    val id: String,
    val title: String,
    val description: String?,
    val cost: Int,
    @SerialName("min_level") val minLevel: Int?,
)

/** Server backups (ADR 0015), seen and changed by the server admin only. */
@Serializable
data class Backup(
    val webdav: WebDav,
    val keep: Int,
    @SerialName("last_run") val lastRun: BackupRun? = null,
    val local: List<BackupCopy> = emptyList(),
)

@Serializable
data class WebDav(
    val enabled: Boolean,
    val url: String? = null,
    val username: String? = null,
    @SerialName("password_set") val passwordSet: Boolean = false,
)

@Serializable
data class BackupRun(
    val at: String,
    val ok: Boolean,
    val uploaded: Boolean,
    val error: String? = null,
    @SerialName("size_bytes") val sizeBytes: Long? = null,
)

@Serializable
data class BackupCopy(
    val name: String,
    @SerialName("size_bytes") val sizeBytes: Long,
    @SerialName("created_at") val createdAt: String,
)

@Serializable
data class BackupInput(
    @SerialName("webdav_enabled") val webdavEnabled: Boolean,
    val url: String?,
    val username: String?,
    /** `null` keeps the stored password, `""` removes it. */
    val password: String?,
    val keep: Int,
)

@Serializable
data class RewardInput(
    val title: String,
    val description: String?,
    val cost: Int,
    @SerialName("min_level") val minLevel: Int?,
)

@Serializable
data class Redemption(
    val id: String,
    val title: String,
    @SerialName("user_id") val userId: String?,
    val cost: Int,
    @SerialName("created_at") val createdAt: String,
)

@Serializable
data class Items<T>(
    val items: List<T>,
)
