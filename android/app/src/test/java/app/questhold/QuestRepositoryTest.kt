// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Api
import app.questhold.data.CompleteResult
import app.questhold.data.QuestRepository
import app.questhold.data.Session
import app.questhold.data.TokenRefresher
import app.questhold.data.createApi
import app.questhold.data.httpClient
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.runTest
import mockwebserver3.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private fun quest(
    id: String,
    status: String = "open",
    dueAt: String? = null,
) = """{"id":"$id","title":"Dishes $id","description":null,"difficulty":"easy","xp_reward":20,
    |"assignee_id":null,"accepted_by":null,"due_date":null,"due_time":null,"due_at":${dueAt?.let { "\"$it\"" }},
    |"status":"$status","story_status":"ready","story":{"title":"The dragon's plates","text":"Wash them."},
    |"series_id":null,"recurrence":null,"completion":null,"created_by":"u1",
    |"created_at":"2026-12-01T10:00:00Z","updated_at":"2026-12-01T10:00:00Z"}
    """.trimMargin()

private fun page(vararg items: String) = json("""{"items":[${items.joinToString(",")}],"next_cursor":null}""")

private const val COMPLETION =
    """{"quest_id":"q1","completed_by":"u1","completed_at":"2026-12-08T18:00:00Z",
    "awards":[{"user_id":"u1","reason":"completed","amount":20,"level_before":1,"level_after":2}]}"""

class QuestRepositoryTest {
    private val web = MockWebServer()
    private val dao = FakeCacheDao()
    private val server = FakeServerStore()
    private val tokens = FakeTokenStore()
    private var scheduled = 0
    private lateinit var api: Api
    private lateinit var repository: QuestRepository

    @Before
    fun setUp() {
        web.start()
        server.url.value = web.url("/").toString()
        tokens.session.value = Session("a", "r", "u1", "Alice")
        val refresher = TokenRefresher(tokens) { api }
        api = createApi(httpClient(server, tokens, refresher) { "en" })
        repository = QuestRepository(api, dao) { scheduled++ }
    }

    @After
    fun tearDown() {
        web.close()
    }

    @Test
    fun refreshCachesOpenQuestsByDueDate() =
        runTest {
            web.enqueue(page(quest("q2"), quest("q1", dueAt = "2026-12-09T18:00:00Z")))
            web.enqueue(page())
            repository.refresh()
            assertEquals(listOf("q1", "q2"), repository.open.first().map { it.quest.id })
            assertEquals("/api/v1/quests?status=open&limit=200", web.takeRequest().target)
        }

    @Test
    fun completingOfflineQueuesAndSyncsLater() =
        runTest {
            web.enqueue(page(quest("q1")))
            web.enqueue(page())
            repository.refresh()
            val open =
                repository.open
                    .first()
                    .single()
                    .quest
            web.close() // the device goes offline

            val result = repository.complete(open, "u1", listOf("u2"))

            assertEquals(CompleteResult.Queued, result)
            assertEquals(1, scheduled)
            assertTrue(repository.open.first().isEmpty())
            val done = repository.completed.first().single()
            assertTrue(done.pendingSync)

            // Back online: the queued completion is sent with its helpers, then the cache refreshes.
            val online = MockWebServer()
            online.start()
            server.url.value = online.url("/").toString()
            online.enqueue(json(COMPLETION))
            online.enqueue(page())
            online.enqueue(page(quest("q1", status = "completed")))
            assertTrue(repository.sync())
            val sent = online.takeRequest()
            assertEquals("/api/v1/quests/q1/complete", sent.target)
            assertEquals("""{"helper_ids":["u2"]}""", sent.body?.utf8())
            assertFalse(
                repository.completed
                    .first()
                    .single()
                    .pendingSync,
            )
            online.close()
        }

    @Test
    fun refusedQueuedCompletionIsDropped() =
        runTest {
            web.enqueue(page(quest("q1")))
            web.enqueue(page())
            repository.refresh()
            val open =
                repository.open
                    .first()
                    .single()
                    .quest
            val port = web.port
            web.close()
            repository.complete(open, "u1", emptyList())

            val online = MockWebServer()
            online.start(port)
            online.enqueue(json("""{"error":{"code":"already_completed","message":"Done already."}}""", code = 409))
            online.enqueue(page())
            online.enqueue(page())
            assertTrue(repository.sync())
            assertTrue(dao.pending.value.isEmpty())
            assertTrue(repository.completed.first().isEmpty())
            online.close()
        }
}
