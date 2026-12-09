// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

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
