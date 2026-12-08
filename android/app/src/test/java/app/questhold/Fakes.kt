// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.CacheDao
import app.questhold.data.CacheEntry
import app.questhold.data.PendingCompletion
import app.questhold.data.QuestEntity
import app.questhold.data.ServerStore
import app.questhold.data.Session
import app.questhold.data.TokenStore
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.update
import mockwebserver3.MockResponse

fun json(
    body: String,
    code: Int = 200,
) = MockResponse
    .Builder()
    .code(code)
    .addHeader("Content-Type", "application/json")
    .body(body)
    .build()

class FakeServerStore : ServerStore {
    override val url = MutableStateFlow<String?>(null)

    override suspend fun save(url: String) {
        this.url.value = url
    }
}

class FakeTokenStore : TokenStore {
    override val session = MutableStateFlow<Session?>(null)

    override suspend fun save(session: Session) {
        this.session.value = session
    }

    override suspend fun clear() {
        session.value = null
    }
}

/** In-memory cache with the same ordering as the Room queries. */
class FakeCacheDao : CacheDao {
    val quests = MutableStateFlow<Map<String, QuestEntity>>(emptyMap())
    val entries = MutableStateFlow<Map<String, CacheEntry>>(emptyMap())
    val pending = MutableStateFlow<Map<String, PendingCompletion>>(emptyMap())

    override fun openQuests(): Flow<List<QuestEntity>> =
        quests.map { all -> all.values.filter { it.status == "open" }.sortedWith(compareBy({ it.sortKey }, { it.id })) }

    override fun completedQuests(): Flow<List<QuestEntity>> =
        quests.map { all -> all.values.filter { it.status == "completed" }.sortedByDescending { it.sortKey } }

    override fun quest(id: String): Flow<QuestEntity?> = quests.map { it[id] }

    override suspend fun upsertQuests(quests: List<QuestEntity>) =
        this.quests.update {
            it +
                quests.associateBy { q -> q.id }
        }

    override suspend fun deleteQuest(id: String) = quests.update { it - id }

    override suspend fun deleteSyncedQuests() = quests.update { all -> all.filterKeys { it in pending.value } }

    override fun entry(key: String): Flow<CacheEntry?> = entries.map { it[key] }

    override suspend fun putEntry(entry: CacheEntry) = entries.update { it + (entry.key to entry) }

    override suspend fun deleteEntry(key: String) = entries.update { it - key }

    override suspend fun pendingCompletions(): List<PendingCompletion> = pending.value.values.toList()

    override fun pendingIds(): Flow<List<String>> = pending.map { it.keys.toList() }

    override suspend fun addPending(pending: PendingCompletion) =
        this.pending.update {
            it +
                (pending.questId to pending)
        }

    override suspend fun deletePending(questId: String) = pending.update { it - questId }

    override suspend fun clearQuests() = quests.update { emptyMap() }

    override suspend fun clearEntries() = entries.update { emptyMap() }

    override suspend fun clearPending() = pending.update { emptyMap() }
}
