// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable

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
data class PasswordConfirmation(
    val password: String,
)

@Serializable
data class PasswordChange(
    @SerialName("current_password") val currentPassword: String,
    @SerialName("new_password") val newPassword: String,
)

@Serializable
data class PasswordReset(
    val username: String,
    val code: String,
    @SerialName("new_password") val newPassword: String,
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

@Serializable
data class Page<T>(
    val items: List<T>,
    @SerialName("next_cursor") val nextCursor: String? = null,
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
data class Items<T>(
    val items: List<T>,
)
