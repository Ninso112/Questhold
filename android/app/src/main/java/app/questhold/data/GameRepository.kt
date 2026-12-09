// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import javax.inject.Inject
import javax.inject.Singleton

private const val DEEDS_LIMIT = 30
private const val REDEMPTIONS_LIMIT = 30
private const val STATS_DAYS = 7

/** Heroes and party play (ADR 0012-0014): read live from the server, nothing of it is cached. */
@Suppress("TooManyFunctions")
@Singleton
class GameRepository
    @Inject
    constructor(
        private val api: Api,
        private val party: PartyRepository,
        private val dao: CacheDao,
    ) {
        suspend fun profile(id: String) = outcome { api.heroProfile(id) }

        suspend fun deeds(id: String) = outcome { api.deeds(id, DEEDS_LIMIT).items }

        suspend fun stats() = outcome { api.partyStats(STATS_DAYS) }

        suspend fun boss() = outcome { api.boss() }

        suspend fun items() = outcome { api.items().items }

        suspend fun uploadAvatar(jpeg: ByteArray) =
            party.storeMe { api.uploadAvatar(jpeg.toRequestBody("image/jpeg".toMediaType())) }

        suspend fun questPhoto(id: String) = outcome { api.questPhoto(id).use { it.bytes() } }

        suspend fun deleteAvatar() = party.storeMe { api.deleteAvatar() }

        suspend fun buyItem(key: String) = party.storeMe { api.buyItem(key) }

        suspend fun showItem(
            key: String,
            displayed: Boolean,
        ) = outcome { api.showItem(key, buildJsonObject { put("displayed", displayed) }) }

        suspend fun adoptPet(
            species: String,
            name: String,
        ) = party.storeMe {
            api.adoptPet(
                buildJsonObject {
                    put("species", species)
                    put("name", name.trim())
                },
            )
        }

        suspend fun feedPet() = party.storeMe { api.feedPet() }

        suspend fun buyShield() = party.storeMe { api.buyShield() }

        suspend fun rewards() = outcome { api.rewards().items }

        suspend fun createReward(input: RewardInput) = outcome { api.createReward(input) }

        suspend fun updateReward(
            id: String,
            input: RewardInput,
        ) = outcome { api.updateReward(id, input) }

        suspend fun archiveReward(id: String) = outcome { api.archiveReward(id) }

        suspend fun redeem(id: String): Outcome<Redemption> {
            val result = outcome { api.redeem(id) }
            if (result is Outcome.Ok) party.refreshMe()
            return result
        }

        suspend fun redemptions() = outcome { api.redemptions(REDEMPTIONS_LIMIT).items }

        suspend fun undoRedemption(id: String) = outcome { api.undoRedemption(id) }

        suspend fun offerSwap(offer: SwapOffer): Outcome<Swap> {
            val result = outcome { api.offerSwap(offer) }
            party.refreshSwaps()
            return result
        }

        /** [decision]: `accept` or `decline`; `withdraw` for one's own offer. */
        suspend fun decideSwap(
            id: String,
            decision: String,
        ): Outcome<Unit> {
            val result =
                outcome {
                    if (decision == "withdraw") api.withdrawSwap(id) else api.decideSwap(id, decision)
                    Unit
                }
            party.refreshSwaps()
            return result
        }

        /** Puts gold on a quest (a negative [amount] withdraws one's stake). */
        suspend fun bounty(
            questId: String,
            amount: Int,
        ): Outcome<Quest> {
            val result =
                outcome {
                    val quest =
                        if (amount > 0) {
                            api.addBounty(questId, buildJsonObject { put("amount", amount) })
                        } else {
                            api.withdrawBounty(questId)
                        }
                    dao.upsertQuests(listOf(entity(quest)))
                    quest
                }
            if (result is Outcome.Ok) party.refreshMe()
            return result
        }
    }
