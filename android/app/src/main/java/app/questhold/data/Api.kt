// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import retrofit2.http.Body
import retrofit2.http.GET
import retrofit2.http.POST
import retrofit2.http.Url

/** Questhold API v1, see `api/openapi.yaml`. Paths are relative to the configured server. */
interface Api {
    /** Absolute URL: used to check a server before it is saved. */
    @GET
    suspend fun meta(
        @Url url: String,
    ): Meta

    @POST("api/v1/auth/login")
    suspend fun login(
        @Body body: LoginRequest,
    ): AuthResponse

    @POST("api/v1/auth/register")
    suspend fun register(
        @Body body: RegisterRequest,
    ): AuthResponse

    @POST("api/v1/auth/refresh")
    suspend fun refresh(
        @Body body: RefreshRequest,
    ): AuthResponse

    @POST("api/v1/auth/logout")
    suspend fun logout(
        @Body body: RefreshRequest,
    )

    @GET("api/v1/me")
    suspend fun me(): Me
}

const val API_VERSION = 1

@Serializable
data class Meta(
    @SerialName("api_version") val apiVersion: String,
    @SerialName("min_app_version_code") val minAppVersionCode: Int,
    val registration: String,
    @SerialName("setup_required") val setupRequired: Boolean,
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

@Serializable
data class Me(
    @SerialName("user_id") val userId: String,
    val username: String,
    @SerialName("display_name") val displayName: String,
    val locale: String,
    val level: Int,
    @SerialName("party_id") val partyId: String? = null,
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
