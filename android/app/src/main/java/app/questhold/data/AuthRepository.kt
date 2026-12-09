// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import app.questhold.BuildConfig
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.serialization.SerializationException
import retrofit2.HttpException
import java.io.IOException
import javax.inject.Inject
import javax.inject.Singleton

/** Result of a server call: the value or something the UI can explain. */
sealed interface Outcome<out T> {
    data class Ok<T>(
        val value: T,
    ) : Outcome<T>

    /** The server refused; [message] is already in the app's language. */
    data class Refused(
        val code: String,
        val message: String,
    ) : Outcome<Nothing>

    data object Offline : Outcome<Nothing>

    data object Unexpected : Outcome<Nothing>
}

/** Runs [block] and maps network and server errors to an [Outcome]. */
suspend fun <T> outcome(block: suspend () -> T): Outcome<T> =
    try {
        Outcome.Ok(block())
    } catch (e: HttpException) {
        val body = e.response()?.errorBody()?.string()
        val error = body?.let { runCatching { json.decodeFromString<ErrorBody>(it).error }.getOrNull() }
        error?.let { Outcome.Refused(it.code, it.message) } ?: Outcome.Unexpected
    } catch (ignored: IOException) {
        Outcome.Offline
    } catch (ignored: SerializationException) {
        Outcome.Unexpected
    }

sealed interface ServerCheck {
    data class Ok(
        val url: String,
        val meta: Meta,
    ) : ServerCheck

    data object InvalidUrl : ServerCheck

    data object HttpsRequired : ServerCheck

    data object Unreachable : ServerCheck

    data object NotQuesthold : ServerCheck

    data object AppTooOld : ServerCheck

    data object ServerTooOld : ServerCheck
}

@Singleton
class AuthRepository
    @Inject
    constructor(
        private val api: Api,
        private val tokens: TokenStore,
        private val server: ServerStore,
        private val cache: CacheDao,
    ) {
        val serverUrl: Flow<String?> = server.url
        val session: Flow<Session?> = tokens.session

        /** Checks a server address and its compatibility with this app, without saving it. */
        suspend fun checkServer(input: String): ServerCheck {
            val url =
                normalizeServerUrl(input, allowHttp = BuildConfig.DEBUG)
                    ?: return if (normalizeServerUrl(input, allowHttp = true) != null) {
                        ServerCheck.HttpsRequired
                    } else {
                        ServerCheck.InvalidUrl
                    }
            val meta =
                when (val result = outcome { api.meta(url.resolve("api/v1/meta").toString()) }) {
                    is Outcome.Ok -> result.value
                    Outcome.Offline -> return ServerCheck.Unreachable
                    else -> return ServerCheck.NotQuesthold
                }
            val apiVersion = meta.apiVersion.toIntOrNull() ?: return ServerCheck.NotQuesthold
            return when {
                apiVersion > API_VERSION || meta.minAppVersionCode > BuildConfig.VERSION_CODE -> ServerCheck.AppTooOld
                apiVersion < API_VERSION -> ServerCheck.ServerTooOld
                else -> ServerCheck.Ok(url.toString(), meta)
            }
        }

        /** Checks the saved server again, e.g. for its registration settings. */
        suspend fun checkCurrentServer(): ServerCheck = checkServer(currentServer().orEmpty())

        suspend fun useServer(url: String) {
            if (url != currentServer()) {
                tokens.clear()
                cache.clear()
            }
            server.save(url)
        }

        suspend fun login(
            login: String,
            password: String,
        ): Outcome<Unit> = signIn { api.login(LoginRequest(login.trim(), password)) }

        suspend fun register(request: RegisterRequest): Outcome<Unit> = signIn { api.register(request) }

        /** Ends the session on the server (best effort) and forgets it locally. */
        suspend fun logout() {
            // No more pushes for this account on this device (best effort, as the sign-out itself).
            cache.entry("device").first()?.let { outcome { api.unregisterDevice(it.json) } }
            tokens.current()?.let { outcome { api.logout(RefreshRequest(it.refreshToken)) } }
            tokens.clear()
            cache.clear()
        }

        /** The server answers with fresh tokens; every other session of the account ends. */
        suspend fun changePassword(
            current: String,
            new: String,
        ): Outcome<*> {
            val result = outcome { api.changePassword(PasswordChange(current, new)) }
            if (result is Outcome.Ok) tokens.save(result.value.toSession())
            return result
        }

        /** Sets a new password with an admin's reset code, then signs in with it. */
        suspend fun resetPassword(
            username: String,
            code: String,
            password: String,
        ): Outcome<Unit> =
            when (val result = outcome { api.resetPassword(PasswordReset(username.trim(), code.trim(), password)) }) {
                is Outcome.Ok -> login(username, password)
                else -> result
            }

        /** Deletes the account on the server and forgets everything of it here. */
        suspend fun deleteAccount(password: String): Outcome<Unit> {
            val result = outcome { api.deleteMe(PasswordConfirmation(password)) }
            if (result is Outcome.Ok) {
                tokens.clear()
                cache.clear()
            }
            return result
        }

        private suspend fun currentServer(): String? = server.url.first()

        private suspend fun signIn(call: suspend () -> AuthResponse): Outcome<Unit> =
            when (val result = outcome(call)) {
                is Outcome.Ok -> {
                    cache.clear() // nothing of a previous account stays
                    Outcome.Ok(tokens.save(result.value.toSession()))
                }
                is Outcome.Refused -> result
                Outcome.Offline -> Outcome.Offline
                Outcome.Unexpected -> Outcome.Unexpected
            }
    }
