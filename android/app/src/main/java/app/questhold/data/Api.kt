// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.json.JsonObject
import okhttp3.RequestBody
import okhttp3.ResponseBody
import retrofit2.http.Body
import retrofit2.http.DELETE
import retrofit2.http.GET
import retrofit2.http.HTTP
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

    @HTTP(method = "DELETE", path = "api/v1/me", hasBody = true)
    suspend fun deleteMe(
        @Body body: PasswordConfirmation,
    )

    @POST("api/v1/me/password")
    suspend fun changePassword(
        @Body body: PasswordChange,
    ): AuthResponse

    @POST("api/v1/auth/password-reset")
    suspend fun resetPassword(
        @Body body: PasswordReset,
    )

    @POST("api/v1/party/leave")
    suspend fun leaveParty()

    @GET("api/v1/party/invites")
    suspend fun invites(): Items<Invite>

    @DELETE("api/v1/party/invites/{id}")
    suspend fun revokeInvite(
        @Path("id") id: String,
    )

    @PATCH("api/v1/party/members/{id}")
    suspend fun updateMember(
        @Path("id") id: String,
        @Body body: MemberUpdate,
    ): Member

    @DELETE("api/v1/party/members/{id}")
    suspend fun removeMember(
        @Path("id") id: String,
    )

    @POST("api/v1/party/members/{id}/password-reset")
    suspend fun resetCode(
        @Path("id") id: String,
    ): ResetCode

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

    @GET("api/v1/meta")
    suspend fun serverMeta(): Meta

    @PUT("api/v1/me/avatar")
    suspend fun uploadAvatar(
        @Body body: RequestBody,
    ): Me

    @DELETE("api/v1/me/avatar")
    suspend fun deleteAvatar(): Me

    @GET("api/v1/users/{id}/avatar")
    suspend fun avatar(
        @Path("id") id: String,
        @Query("rev") rev: Int,
    ): ResponseBody

    @GET("api/v1/party/members/{id}/profile")
    suspend fun heroProfile(
        @Path("id") id: String,
    ): HeroProfile

    @GET("api/v1/party/members/{id}/deeds")
    suspend fun deeds(
        @Path("id") id: String,
        @Query("limit") limit: Int,
    ): Page<Deed>

    @GET("api/v1/party/stats")
    suspend fun partyStats(
        @Query("days") days: Int,
    ): PartyStats

    @GET("api/v1/party/boss")
    suspend fun boss(): Boss

    @GET("api/v1/party/swaps")
    suspend fun swaps(): Items<Swap>

    @POST("api/v1/party/swaps")
    suspend fun offerSwap(
        @Body body: SwapOffer,
    ): Swap

    @DELETE("api/v1/party/swaps/{id}")
    suspend fun withdrawSwap(
        @Path("id") id: String,
    )

    @POST("api/v1/party/swaps/{id}/{decision}")
    suspend fun decideSwap(
        @Path("id") id: String,
        @Path("decision") decision: String,
    ): Swap

    @POST("api/v1/quests/{id}/bounty")
    suspend fun addBounty(
        @Path("id") id: String,
        @Body body: JsonObject,
    ): Quest

    @DELETE("api/v1/quests/{id}/bounty")
    suspend fun withdrawBounty(
        @Path("id") id: String,
    ): Quest

    @GET("api/v1/items")
    suspend fun items(): ItemCatalog

    @POST("api/v1/me/items/{key}/buy")
    suspend fun buyItem(
        @Path("key") key: String,
    ): Me

    @PATCH("api/v1/me/items/{key}")
    suspend fun showItem(
        @Path("key") key: String,
        @Body body: JsonObject,
    )

    @PUT("api/v1/me/pet")
    suspend fun adoptPet(
        @Body body: JsonObject,
    ): Me

    @POST("api/v1/me/pet/feed")
    suspend fun feedPet(): Me

    @POST("api/v1/me/shields")
    suspend fun buyShield(): Me

    @GET("api/v1/party/rewards")
    suspend fun rewards(): Items<Reward>

    @POST("api/v1/party/rewards")
    suspend fun createReward(
        @Body body: RewardInput,
    ): Reward

    @PATCH("api/v1/party/rewards/{id}")
    suspend fun updateReward(
        @Path("id") id: String,
        @Body body: RewardInput,
    ): Reward

    @DELETE("api/v1/party/rewards/{id}")
    suspend fun archiveReward(
        @Path("id") id: String,
    )

    @POST("api/v1/party/rewards/{id}/redeem")
    suspend fun redeem(
        @Path("id") id: String,
    ): Redemption

    @GET("api/v1/party/redemptions")
    suspend fun redemptions(
        @Query("limit") limit: Int,
    ): Page<Redemption>

    @DELETE("api/v1/party/redemptions/{id}")
    suspend fun undoRedemption(
        @Path("id") id: String,
    )

    @PUT("api/v1/quests/{id}/steps/{step}")
    suspend fun checkStep(
        @Path("id") id: String,
        @Path("step") step: String,
        @Body body: StepCheck,
    ): Quest

    @PUT("api/v1/quests/{id}/photo")
    suspend fun putQuestPhoto(
        @Path("id") id: String,
        @Body body: RequestBody,
    ): Quest

    @GET("api/v1/quests/{id}/photo")
    suspend fun questPhoto(
        @Path("id") id: String,
    ): ResponseBody

    @DELETE("api/v1/quests/{id}/photo")
    suspend fun deleteQuestPhoto(
        @Path("id") id: String,
    )

    @GET("api/v1/maintenance")
    suspend fun maintenance(): Items<MaintenanceTask>

    @GET("api/v1/party/templates")
    suspend fun templates(): Items<Template>

    @POST("api/v1/party/templates")
    suspend fun createTemplate(
        @Body body: TemplateInput,
    ): Template

    @DELETE("api/v1/party/templates/{id}")
    suspend fun deleteTemplate(
        @Path("id") id: String,
    )

    @GET("api/v1/party/rooms")
    suspend fun rooms(): Items<Room>

    @POST("api/v1/party/rooms")
    suspend fun createRoom(
        @Body body: RoomInput,
    ): Room

    @PUT("api/v1/party/rooms/{id}")
    suspend fun renameRoom(
        @Path("id") id: String,
        @Body body: RoomInput,
    ): Room

    @DELETE("api/v1/party/rooms/{id}")
    suspend fun deleteRoom(
        @Path("id") id: String,
    )

    @GET("api/v1/party/shopping")
    suspend fun shopping(): Items<ShoppingItem>

    @POST("api/v1/party/shopping")
    suspend fun addShopping(
        @Body body: ShoppingInput,
    ): ShoppingItem

    @PUT("api/v1/party/shopping/{id}")
    suspend fun checkShopping(
        @Path("id") id: String,
        @Body body: ShoppingCheck,
    ): ShoppingItem

    @DELETE("api/v1/party/shopping/{id}")
    suspend fun deleteShopping(
        @Path("id") id: String,
    )

    @DELETE("api/v1/party/shopping/checked")
    suspend fun clearShopping()

    @PUT("api/v1/me/rest")
    suspend fun setRest(
        @Body body: Rest,
    ): Me

    @DELETE("api/v1/me/rest")
    suspend fun endRest(): Me

    @PUT("api/v1/me/talents/{key}")
    suspend fun raiseTalent(
        @Path("key") key: String,
    ): Me

    @DELETE("api/v1/me/talents")
    suspend fun resetTalents(): Me

    @POST("api/v1/me/consumables/{key}/buy")
    suspend fun buyConsumable(
        @Path("key") key: String,
    ): Me

    @POST("api/v1/me/consumables/{key}/use")
    suspend fun useConsumable(
        @Path("key") key: String,
    ): Me

    @POST("api/v1/me/wheel")
    suspend fun spinWheel(): Spin

    @GET("api/v1/party/adventure")
    suspend fun adventure(): Adventure

    @GET("api/v1/party/duels")
    suspend fun duels(): Items<Duel>

    @POST("api/v1/party/buildings/{key}/donate")
    suspend fun donate(
        @Path("key") key: String,
        @Body body: Donation,
    ): Adventure

    @POST("api/v1/party/duels")
    suspend fun challenge(
        @Body body: DuelChallenge,
    ): Duel

    @POST("api/v1/party/duels/{id}/accept")
    suspend fun acceptDuel(
        @Path("id") id: String,
    ): Duel

    @POST("api/v1/party/duels/{id}/decline")
    suspend fun declineDuel(
        @Path("id") id: String,
    )

    @DELETE("api/v1/party/duels/{id}")
    suspend fun withdrawDuel(
        @Path("id") id: String,
    )

    @PUT("api/v1/feed/{id}/reaction")
    suspend fun react(
        @Path("id") id: String,
        @Body body: ReactionInput,
    ): Activity

    @POST("api/v1/party/thanks")
    suspend fun thank(
        @Body body: ThanksInput,
    ): Activity

    @GET("api/v1/party/stats/monthly")
    suspend fun monthlyStats(
        @Query("months") months: Int,
    ): MonthlyStats

    @GET("api/v1/me/link")
    suspend fun linkState(): LinkState

    @POST("api/v1/me/link")
    suspend fun createLink(): Link

    @DELETE("api/v1/me/link")
    suspend fun deleteLink()

    @GET("api/v1/admin/backup")
    suspend fun backup(): Backup

    @PUT("api/v1/admin/backup")
    suspend fun updateBackup(
        @Body body: BackupInput,
    ): Backup

    @POST("api/v1/admin/backup/run")
    suspend fun runBackup(): Backup
}

const val API_VERSION = 1
