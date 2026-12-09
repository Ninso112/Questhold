// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.map
import java.time.Instant
import javax.inject.Inject
import javax.inject.Singleton

/** Sends queued completions when the network is back (WorkManager in the app, a fake in tests). */
fun interface SyncScheduler {
    fun schedule()
}

data class QuestItem(
    val quest: Quest,
    /** Completed on this device but not yet sent to the server. */
    val pendingSync: Boolean,
)

sealed interface CompleteResult {
    data class Done(
        val completion: Completion,
    ) : CompleteResult

    /** Offline: saved and sent later; XP shows the quest's reward until then. */
    data object Queued : CompleteResult

    data class Failed(
        val outcome: Outcome<Nothing>,
    ) : CompleteResult
}

/** Number of quests fetched per refresh; a household rarely has more open at once. */
private const val OPEN_LIMIT = 200
private const val DONE_LIMIT = 50

/**
 * Quests come from the local cache, so the quest log works offline; [refresh] replaces the cache
 * with the server's state. Completing offline queues the completion for [sync].
 */
@Singleton
class QuestRepository
    @Inject
    constructor(
        private val api: Api,
        private val dao: CacheDao,
        private val scheduler: SyncScheduler,
    ) {
        val open: Flow<List<QuestItem>> = items(dao.openQuests())
        val completed: Flow<List<QuestItem>> = items(dao.completedQuests())

        fun quest(id: String): Flow<QuestItem?> =
            combine(dao.quest(id), dao.pendingIds()) { entity, pending ->
                entity?.let { QuestItem(decode(it), it.id in pending) }
            }

        suspend fun refresh(): Outcome<Unit> =
            outcome {
                val open = api.quests("open", OPEN_LIMIT).items
                val done = api.quests("completed", DONE_LIMIT).items
                val pending = dao.pendingCompletions().map { it.questId }.toSet()
                dao.replaceQuests((open + done).filter { it.id !in pending }.map(::entity))
            }

        suspend fun save(
            id: String?,
            draft: QuestDraft,
        ): Outcome<Quest> =
            outcome {
                val quest = if (id == null) api.createQuest(draft) else api.updateQuest(id, draft)
                dao.upsertQuests(listOf(entity(quest)))
                quest
            }

        /** A change that answers with the quest (a step, a photo); the cache keeps it. */
        suspend fun change(call: suspend (Api) -> Quest): Outcome<Quest> =
            outcome {
                val quest = call(api)
                dao.upsertQuests(listOf(entity(quest)))
                quest
            }

        suspend fun delete(id: String): Outcome<Unit> =
            outcome {
                api.deleteQuest(id)
                dao.deleteQuest(id)
            }

        suspend fun setAccepted(
            id: String,
            accepted: Boolean,
        ): Outcome<Unit> =
            outcome {
                val quest = if (accepted) api.accept(id) else api.unaccept(id)
                dao.upsertQuests(listOf(entity(quest)))
            }

        suspend fun complete(
            quest: Quest,
            userId: String,
            helperIds: List<String>,
        ): CompleteResult =
            when (val result = outcome { api.complete(quest.id, CompleteRequest(helperIds)) }) {
                is Outcome.Ok -> {
                    dao.upsertQuests(listOf(entity(quest.copy(status = "completed", completion = result.value))))
                    refresh() // a recurring quest has a new occurrence now
                    CompleteResult.Done(result.value)
                }
                Outcome.Offline -> {
                    dao.addPending(PendingCompletion(quest.id, json.encodeToString(helperIds)))
                    val local = Completion(quest.id, userId, Instant.now().toString(), emptyList())
                    dao.upsertQuests(listOf(entity(quest.copy(status = "completed", completion = local))))
                    scheduler.schedule()
                    CompleteResult.Queued
                }
                is Outcome.Refused -> CompleteResult.Failed(result)
                Outcome.Unexpected -> CompleteResult.Failed(Outcome.Unexpected)
            }

        /**
         * Sends queued completions; false if the server could not be reached (try again later).
         * A completion the server refuses (e.g. someone else finished the quest first) is dropped.
         */
        suspend fun sync(): Boolean {
            for (pending in dao.pendingCompletions()) {
                val helpers = json.decodeFromString<List<String>>(pending.helperIds)
                when (outcome { api.complete(pending.questId, CompleteRequest(helpers)) }) {
                    Outcome.Offline -> return false
                    else -> dao.deletePending(pending.questId)
                }
            }
            return refresh() != Outcome.Offline
        }

        private fun items(entities: Flow<List<QuestEntity>>): Flow<List<QuestItem>> =
            combine(entities, dao.pendingIds()) { list, pending ->
                list.map { QuestItem(decode(it), it.id in pending) }
            }

        private fun decode(entity: QuestEntity) = json.decodeFromString<Quest>(entity.json)
    }

private const val NO_DUE = "9999"

fun entity(quest: Quest) =
    QuestEntity(
        id = quest.id,
        status = quest.status,
        sortKey = if (quest.isOpen) quest.dueAt ?: NO_DUE else quest.completion?.completedAt.orEmpty(),
        json = json.encodeToString(quest),
    )
