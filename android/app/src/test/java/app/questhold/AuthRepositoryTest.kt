// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import app.questhold.data.Api
import app.questhold.data.AuthRepository
import app.questhold.data.Outcome
import app.questhold.data.ServerCheck
import app.questhold.data.Session
import app.questhold.data.TokenRefresher
import app.questhold.data.createApi
import app.questhold.data.httpClient
import app.questhold.ui.UiError
import app.questhold.ui.onboarding.LoginViewModel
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
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test

private fun auth(
    access: String,
    refresh: String,
) = """{"access_token":"$access","token_type":"Bearer","expires_in":900,"refresh_token":"$refresh",
    |"refresh_expires_at":"2027-01-01T00:00:00Z","user":{"user_id":"u1","username":"alice",
    |"display_name":"Alice","locale":"en","level":1,"party_id":null}}
    """.trimMargin()

@OptIn(ExperimentalCoroutinesApi::class)
class AuthRepositoryTest {
    private val web = MockWebServer()
    private val server = FakeServerStore()
    private val tokens = FakeTokenStore()
    private lateinit var api: Api
    private lateinit var repository: AuthRepository

    @Before
    fun setUp() {
        Dispatchers.setMain(UnconfinedTestDispatcher())
        web.start()
        val refresher = TokenRefresher(tokens) { api }
        api = createApi(httpClient(server, tokens, refresher) { "de" })
        repository = AuthRepository(api, tokens, server, FakeCacheDao())
    }

    @After
    fun tearDown() {
        web.close()
        Dispatchers.resetMain()
    }

    private val base get() = web.url("/").toString()

    private fun meta(
        apiVersion: String = "1",
        minApp: Int = 1,
    ) = json(
        """{"api_version":"$apiVersion","server_version":"0.1.0","min_app_version_code":$minApp,
            |"registration":"invite_only","setup_required":false,"languages":["en"],"difficulties":[]}
        """.trimMargin(),
    )

    @Test
    fun checksServerCompatibility() =
        runTest {
            web.enqueue(meta())
            val ok = repository.checkServer(base)
            assertEquals(ServerCheck.Ok(base, (ok as ServerCheck.Ok).meta), ok)
            assertEquals("/api/v1/meta", web.takeRequest().target)
            web.enqueue(meta(minApp = Int.MAX_VALUE))
            assertEquals(ServerCheck.AppTooOld, repository.checkServer(base))
            web.enqueue(meta(apiVersion = "0"))
            assertEquals(ServerCheck.ServerTooOld, repository.checkServer(base))
            web.enqueue(json("{}", code = 404))
            assertEquals(ServerCheck.NotQuesthold, repository.checkServer(base))
        }

    @Test
    fun signsInAndRotatesTokensOnce() =
        runTest {
            repository.useServer(base)
            web.enqueue(auth("a1", "r1").let(::json))
            assertEquals(Outcome.Ok(Unit), repository.login("alice", "correct horse"))
            val login = web.takeRequest()
            assertEquals("de", login.headers["Accept-Language"])
            assertNull(login.headers["Authorization"])
            assertEquals("a1", tokens.current()?.accessToken)

            // An expired access token is refreshed and the request retried with the new one.
            web.enqueue(json("""{"error":{"code":"unauthorized","message":"x"}}""", code = 401))
            web.enqueue(auth("a2", "r2").let(::json))
            web.enqueue(json("""{"user_id":"u1","username":"alice","display_name":"Alice","locale":"en","level":1}"""))
            val me = api.me()
            assertEquals("Alice", me.displayName)
            assertEquals("Bearer a1", web.takeRequest().headers["Authorization"])
            val refresh = web.takeRequest()
            assertEquals("/api/v1/auth/refresh", refresh.target)
            assertTrue(refresh.body!!.utf8().contains("r1"))
            assertEquals("Bearer a2", web.takeRequest().headers["Authorization"])
            assertEquals("r2", tokens.current()?.refreshToken)
        }

    @Test
    fun invalidRefreshTokenSignsOut() =
        runTest {
            repository.useServer(base)
            tokens.save(Session("a1", "r1", "u1", "Alice"))
            web.enqueue(json("""{"error":{"code":"unauthorized","message":"x"}}""", code = 401))
            web.enqueue(json("""{"error":{"code":"refresh_token_invalid","message":"x"}}""", code = 401))
            assertTrue(runCatching { api.me() }.isFailure)
            assertNull(tokens.current())
        }

    @Test
    fun loginViewModelShowsTheServersMessage() =
        runTest {
            repository.useServer(base)
            val viewModel = LoginViewModel(repository)
            viewModel.signIn()
            assertTrue(viewModel.state.value.error is UiError.Res)

            web.enqueue(json("""{"error":{"code":"invalid_credentials","message":"Falsch."}}""", code = 401))
            viewModel.onLogin("alice")
            viewModel.onPassword("wrong password")
            viewModel.signIn()
            val state = viewModel.state.first { !it.busy }
            assertEquals(UiError.Text("Falsch."), state.error)
        }

    @Test
    fun passwordChangeResetAndDeletionKeepTheSessionRight() =
        runTest {
            repository.useServer(base)
            tokens.save(Session("a1", "r1", "u1", "Alice"))

            // A changed password comes with fresh tokens; the old ones are dead on the server.
            web.enqueue(auth("a2", "r2").let(::json))
            assertTrue(repository.changePassword("old password", "new password!") is Outcome.Ok)
            assertTrue(
                web
                    .takeRequest()
                    .body!!
                    .utf8()
                    .contains(""""current_password":"old password""""),
            )
            assertEquals("r2", tokens.current()?.refreshToken)

            // A reset code sets the password and signs in with it.
            tokens.clear()
            web.enqueue(json("", code = 204))
            web.enqueue(auth("a3", "r3").let(::json))
            assertEquals(Outcome.Ok(Unit), repository.resetPassword(" alice ", " K7QX ", "new password!"))
            assertTrue(
                web
                    .takeRequest()
                    .body!!
                    .utf8()
                    .contains(""""code":"K7QX""""),
            )
            assertEquals("/api/v1/auth/login", web.takeRequest().target)
            assertEquals("a3", tokens.current()?.accessToken)

            // A wrong password keeps the account and the session.
            web.enqueue(json("""{"error":{"code":"password_incorrect","message":"x"}}""", code = 403))
            assertTrue(repository.deleteAccount("wrong") is Outcome.Refused)
            assertEquals("a3", tokens.current()?.accessToken)
            web.enqueue(json("", code = 204))
            assertEquals(Outcome.Ok(Unit), repository.deleteAccount("new password!"))
            web.takeRequest()
            val delete = web.takeRequest()
            assertEquals("DELETE", delete.method)
            assertNull(tokens.current())
        }
}
