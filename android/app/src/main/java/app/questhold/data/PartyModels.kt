// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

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
    val features: Features = Features(),
)

/** The optional game systems that are on in the party (ADR 0019); servers before it have them all. */
@Serializable
data class Features(
    val gold: Boolean = true,
    val boss: Boolean = true,
    val curses: Boolean = true,
    val swaps: Boolean = true,
    val drops: Boolean = true,
    val pets: Boolean = true,
    val perks: Boolean = true,
    val duels: Boolean = true,
    val adventure: Boolean = true,
    val rooms: Boolean = true,
    val shopping: Boolean = true,
    val achievements: Boolean = true,
    val portraits: Boolean = true,
    val chronicle: Boolean = true,
)

@Serializable
data class PartyCreate(
    val name: String,
    @SerialName("time_zone") val timeZone: String,
    /** `simple`, `standard` or `all`. */
    val profile: String = "all",
)

@Serializable
data class JoinRequest(
    @SerialName("invite_code") val inviteCode: String,
)

@Serializable
data class Invite(
    val code: String,
    @SerialName("expires_at") val expiresAt: String,
    val id: String = "",
    val uses: Int = 0,
    @SerialName("max_uses") val maxUses: Int = 1,
)

@Serializable
data class MemberUpdate(
    @SerialName("party_role") val partyRole: String,
)

@Serializable
data class ResetCode(
    val code: String,
    @SerialName("expires_at") val expiresAt: String,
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
