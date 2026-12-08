// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.json.JsonObject
import retrofit2.http.Body
import retrofit2.http.DELETE
import retrofit2.http.GET
import retrofit2.http.PATCH
import retrofit2.http.POST
import retrofit2.http.PUT
import retrofit2.http.Path
import retrofit2.http.Query
import retrofit2.http.Url

/** Questhold API v1, see `api/openapi.yaml`. Paths are relative to the configured server. */
@Suppress("TooManyFunctions")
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

    @PATCH("api/v1/me")
    suspend fun updateMe(
        @Body body: JsonObject,
    ): Me

    @GET("api/v1/party")
    suspend fun party(): Party

    @POST("api/v1/party")
    suspend fun createParty(
        @Body body: PartyCreate,
    ): Party

    @PATCH("api/v1/party")
    suspend fun updateParty(
        @Body body: JsonObject,
    ): Party

    @POST("api/v1/party/join")
    suspend fun joinParty(
        @Body body: JoinRequest,
    ): Party

    @POST("api/v1/party/invites")
    suspend fun createInvite(
        @Body body: JsonObject,
    ): Invite

    @GET("api/v1/quests")
    suspend fun quests(
        @Query("status") status: String,
        @Query("limit") limit: Int,
    ): Page<Quest>

    @GET("api/v1/quests/{id}")
    suspend fun quest(
        @Path("id") id: String,
    ): Quest

    @POST("api/v1/quests")
    suspend fun createQuest(
        @Body body: QuestDraft,
    ): Quest

    @PATCH("api/v1/quests/{id}")
    suspend fun updateQuest(
        @Path("id") id: String,
        @Body body: QuestDraft,
    ): Quest

    @DELETE("api/v1/quests/{id}")
    suspend fun deleteQuest(
        @Path("id") id: String,
    )

    @POST("api/v1/quests/{id}/accept")
    suspend fun accept(
        @Path("id") id: String,
    ): Quest

    @DELETE("api/v1/quests/{id}/accept")
    suspend fun unaccept(
        @Path("id") id: String,
    ): Quest

    @POST("api/v1/quests/{id}/complete")
    suspend fun complete(
        @Path("id") id: String,
        @Body body: CompleteRequest,
    ): Completion

    @GET("api/v1/feed")
    suspend fun feed(
        @Query("limit") limit: Int,
    ): Page<Activity>

    @GET("api/v1/party/chronicles")
    suspend fun chronicles(
        @Query("limit") limit: Int,
    ): Page<Chronicle>

    @GET("api/v1/styles")
    suspend fun stylePresets(): StylePresets

    @GET("api/v1/party/style")
    suspend fun partyStyle(): PartyStyle

    @PUT("api/v1/party/style")
    suspend fun setPartyStyle(
        @Body body: StyleInput,
    ): PartyStyle

    @DELETE("api/v1/party/style")
    suspend fun resetPartyStyle(): PartyStyle

    @POST("api/v1/party/style/preview")
    suspend fun previewStory(
        @Body body: StylePreviewRequest,
    ): StoryPreview

    @POST("api/v1/party/style/preview-chronicle")
    suspend fun previewChronicle(
        @Body body: StylePreviewRequest,
    ): ChroniclePreview

    @POST("api/v1/devices")
    suspend fun registerDevice(
        @Body body: DeviceRegistration,
    ): Device

    @DELETE("api/v1/devices/{id}")
    suspend fun unregisterDevice(
        @Path("id") id: String,
    )

    @POST("api/v1/party/style/retell")
    suspend fun retell(): Retell
}

const val API_VERSION = 1
