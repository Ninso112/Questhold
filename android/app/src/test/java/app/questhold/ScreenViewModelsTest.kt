// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Api
import app.questhold.data.AuthRepository
import app.questhold.data.CacheEntry
import app.questhold.data.PartyRepository
import app.questhold.data.Session
import app.questhold.data.TokenRefresher
import app.questhold.data.createApi
import app.questhold.data.httpClient
import app.questhold.ui.Feature
import app.questhold.ui.UiError
import app.questhold.ui.party.FeaturesViewModel
import app.questhold.ui.party.PartyAdminViewModel
import app.questhold.ui.profile.AccountViewModel
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.ExperimentalCoroutinesApi
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.test.UnconfinedTestDispatcher
import kotlinx.coroutines.test.resetMain
import kotlinx.coroutines.test.runTest
import kotlinx.coroutines.test.setMain
import mockwebserver3.MockWebServer
import org.junit.After
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private fun me(
    role: String? = "admin",
    party: String? = "p1",
) = """{"user_id":"u1","username":"alice","display_name":"Alice","locale":"en","level":1,
    |"party_id":${party?.let { "\"$it\"" }},"party_role":${role?.let { "\"$it\"" }}}
    """.trimMargin()

private fun party(gold: Boolean = true) =
    """{"id":"p1","name":"Home","time_zone":"Europe/Berlin","chronicle":{"time":"20:00","when_empty":"skip"},
    |"members":[{"user_id":"u2","username":"bob","display_name":"Bob","level":1,"title_key":"novice","xp":0,
    |"level_xp_start":0,"level_xp_next":100,"party_role":"member"}],"features":{"gold":$gold}}
    """.trimMargin()

private const val ERROR_403 = """{"error":{"code":"forbidden","message":"Admins only."}}"""

/** The view models of the account, party admin and feature screens against a fake server. */
@OptIn(ExperimentalCoroutinesApi::class)
class ScreenViewModelsTest {
    private val web = MockWebServer()
    private val server = FakeServerStore()
    private val tokens = FakeTokenStore()
    private val cache = FakeCacheDao()
    private lateinit var api: Api
    private lateinit var auth: AuthRepository
    private lateinit var party: PartyRepository

    @Before
    fun setUp() =
        runTest {
            Dispatchers.setMain(UnconfinedTestDispatcher())
            web.start()
            val refresher = TokenRefresher(tokens) { api }
            api = createApi(httpClient(server, tokens, refresher) { "en" })
            auth = AuthRepository(api, tokens, server, cache)
            party = PartyRepository(api, cache)
            server.save(web.url("/").toString())
            tokens.save(Session("a1", "r1", "u1", "Alice"))
            cache.putEntry(CacheEntry("me", me()))
            cache.putEntry(CacheEntry("party", party()))
        }

    @After
    fun tearDown() {
        web.close()
        Dispatchers.resetMain()
    }

    @Test
    fun accountChecksThePasswordAndLeavesTheParty() =
        runTest {
            val viewModel = AccountViewModel(auth, party)
            assertTrue(viewModel.inParty.first { it })

            // A password against the rules never reaches the server.
            assertFalse(viewModel.changePassword("old password", "short"))
            assertEquals(UiError.Res(R.string.register_password_rule), viewModel.state.value.error)
            assertEquals(0, web.requestCount)

            web.enqueue(json("""{"error":{"code":"password_incorrect","message":"Wrong."}}""", 403))
            assertTrue(viewModel.changePassword("wrong password", "a good new password"))
            val failed = viewModel.state.first { !it.busy }
            assertEquals(UiError.Text("Wrong."), failed.error)
            assertFalse(failed.passwordChanged)

            // Leaving drops the cached party, and the profile without one moves the app to the party setup.
            web.enqueue(json("", code = 204))
            web.enqueue(json(me(role = null, party = null)))
            viewModel.leaveParty()
            assertFalse(viewModel.inParty.first { !it })
            assertNull(viewModel.state.first { !it.busy }.error)
            assertNull(cache.entry("party").first())
        }

    @Test
    fun adminViewModelLoadsInvitesAndShowsResetCodes() =
        runTest {
            val viewModel = PartyAdminViewModel(api, party)
            web.enqueue(json("""{"items":[{"id":"i1","code":"ABCD-EFGH","expires_at":"2027-01-01T00:00:00Z"}]}"""))
            viewModel.refresh()
            assertEquals(
                "ABCD-EFGH",
                viewModel.state
                    .first { !it.busy }
                    .invites
                    .single()
                    .code,
            )

            val bob =
                viewModel.members
                    .first { it != null }!!
                    .members
                    .single()
            web.enqueue(json("""{"code":"123456","expires_at":"2027-01-01T00:00:00Z"}"""))
            viewModel.resetCode(bob)
            val reset = viewModel.state.first { !it.busy }.resetCode
            assertEquals("Bob" to "123456", reset?.let { it.first to it.second.code })

            // A refused role change shows the server's message, and the party is read again.
            web.enqueue(json(ERROR_403, 403))
            web.enqueue(json(party()))
            viewModel.setRole(bob, "admin")
            assertEquals(UiError.Text("Admins only."), viewModel.state.first { !it.busy }.error)
            val paths = List(web.requestCount) { web.takeRequest().target }
            assertEquals(listOf("/api/v1/party/members/u2", "/api/v1/party"), paths.takeLast(2))
        }

    @Test
    fun featureSwitchesFollowTheServersAnswer() =
        runTest {
            val viewModel = FeaturesViewModel(party)
            assertTrue(viewModel.admin.first { it })
            assertTrue(viewModel.features.first { it != null }!!.gold)

            web.enqueue(json(party(gold = false)))
            viewModel.set(Feature.Gold, false)
            assertNull(viewModel.state.first { !it.busy }.error)
            assertFalse(viewModel.features.first { it?.gold == false }!!.gold)
            assertEquals("""{"features":{"gold":false}}""", web.takeRequest().body!!.utf8())

            web.enqueue(json(ERROR_403, 403))
            viewModel.set(Feature.Gold, true)
            assertNotNull(viewModel.state.first { !it.busy }.error)
            assertFalse(viewModel.features.value!!.gold)
        }
}
