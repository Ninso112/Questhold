// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import kotlinx.serialization.KSerializer
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import kotlinx.serialization.json.putJsonObject
import java.time.ZoneId
import javax.inject.Inject
import javax.inject.Singleton

private const val FEED_LIMIT = 50
private const val CHRONICLE_LIMIT = 60

/** Profile, party, feed and chronicles: shown from the cache, refreshed from the server. */
@Suppress("TooManyFunctions")
@Singleton
class PartyRepository
    @Inject
    constructor(
        private val api: Api,
        private val dao: CacheDao,
    ) {
        val me: Flow<Me?> = cached("me", Me.serializer())
        val party: Flow<Party?> = cached("party", Party.serializer())
        val feed: Flow<List<Activity>?> = cached("feed", ListSerializer(Activity.serializer()))
        val chronicles: Flow<List<Chronicle>?> = cached("chronicles", ListSerializer(Chronicle.serializer()))
        val meta: Flow<Meta?> = cached("meta", Meta.serializer())
        val swaps: Flow<List<Swap>?> = cached("swaps", ListSerializer(Swap.serializer()))

        suspend fun refreshMeta() = store("meta", Meta.serializer()) { api.serverMeta() }

        suspend fun refreshSwaps() = store("swaps", ListSerializer(Swap.serializer())) { api.swaps().items }

        /** A call that answers with the user: the cached profile follows. */
        suspend fun storeMe(call: suspend () -> Me): Outcome<Me> = store("me", Me.serializer(), call)

        suspend fun refreshMe(): Outcome<Me> = store("me", Me.serializer()) { api.me() }

        /** Refreshes the party; without one (`no_party`) the cached party is dropped. */
        suspend fun refreshParty(): Outcome<Party> {
            val result = store("party", Party.serializer()) { api.party() }
            if (result is Outcome.Refused && result.code == "no_party") dao.deleteEntry("party")
            return result
        }

        suspend fun refreshFeed() = store("feed", ListSerializer(Activity.serializer())) { api.feed(FEED_LIMIT).items }

        suspend fun refreshChronicles() =
            store("chronicles", ListSerializer(Chronicle.serializer())) { api.chronicles(CHRONICLE_LIMIT).items }

        suspend fun createParty(
            name: String,
            profile: String,
        ): Outcome<Party> = joined { api.createParty(PartyCreate(name.trim(), ZoneId.systemDefault().id, profile)) }

        suspend fun joinParty(code: String): Outcome<Party> = joined { api.joinParty(JoinRequest(code.trim())) }

        suspend fun createInvite(): Outcome<Invite> = outcome { api.createInvite(JsonObject(emptyMap())) }

        /** Without a party nothing cached belongs to the player any more; the app goes back to the party setup. */
        suspend fun leaveParty(): Outcome<*> {
            val result = outcome { api.leaveParty() }
            if (result !is Outcome.Ok) return result
            dao.clear()
            return refreshMe()
        }

        suspend fun updateChronicle(settings: ChronicleSettings): Outcome<Party> =
            store("party", Party.serializer()) {
                api.updateParty(
                    buildJsonObject {
                        putJsonObject("chronicle") {
                            put("time", settings.time)
                            put("when_empty", settings.whenEmpty)
                        }
                    },
                )
            }

        /** Turns one game system on or off; the server switches its dependencies along. */
        suspend fun setFeature(
            key: String,
            on: Boolean,
        ): Outcome<Party> =
            store("party", Party.serializer()) {
                api.updateParty(buildJsonObject { putJsonObject("features") { put(key, on) } })
            }

        suspend fun updateMe(change: JsonObject): Outcome<Me> = store("me", Me.serializer()) { api.updateMe(change) }

        private suspend fun joined(call: suspend () -> Party): Outcome<Party> {
            val result = store("party", Party.serializer(), call)
            if (result is Outcome.Ok) refreshMe()
            return result
        }

        private fun <T> cached(
            key: String,
            serializer: KSerializer<T>,
        ): Flow<T?> = dao.entry(key).map { entry -> entry?.let { json.decodeFromString(serializer, it.json) } }

        private suspend fun <T> store(
            key: String,
            serializer: KSerializer<T>,
            call: suspend () -> T,
        ): Outcome<T> =
            outcome {
                val value = call()
                dao.putEntry(CacheEntry(key, json.encodeToString(serializer, value)))
                value
            }
    }
