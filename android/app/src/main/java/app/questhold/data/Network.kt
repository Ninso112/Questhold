// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import androidx.appcompat.app.AppCompatDelegate
import androidx.core.os.LocaleListCompat
import app.questhold.BuildConfig
import dagger.Binds
import dagger.Module
import dagger.Provides
import dagger.hilt.InstallIn
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.runBlocking
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.serialization.json.Json
import okhttp3.Authenticator
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import okhttp3.Interceptor
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.OkHttpClient
import okhttp3.Request
import okhttp3.Response
import okhttp3.Route
import retrofit2.HttpException
import retrofit2.Retrofit
import retrofit2.converter.kotlinx.serialization.asConverterFactory
import java.io.IOException
import java.util.Locale
import javax.inject.Inject
import javax.inject.Provider
import javax.inject.Singleton

/** Retrofit's base URL; requests to it are sent to the configured server instead. */
private const val PLACEHOLDER_BASE = "https://server.invalid/"

val json = Json { ignoreUnknownKeys = true }

/** The app's language (per-app setting, else the system's), as a BCP 47 tag. */
fun appLanguage(): String {
    val locale = AppCompatDelegate.getApplicationLocales()[0] ?: LocaleListCompat.getDefault()[0] ?: Locale.ENGLISH
    return locale.toLanguageTag()
}

/** The app language as the server should store it: a shipped language, else English. */
fun supportedLanguage(): String = appLanguage().substringBefore('-').takeIf { it in BuildConfig.LANGUAGES } ?: "en"

/**
 * Sends API calls to the configured server, with the app language (the server localises its errors)
 * and the access token. The token only goes to the configured server, never to absolute URLs.
 */
class ServerInterceptor(
    private val server: ServerStore,
    private val tokens: TokenStore,
    private val language: () -> String = ::appLanguage,
) : Interceptor {
    override fun intercept(chain: Interceptor.Chain): Response {
        val original = chain.request()
        val request = original.newBuilder().header("Accept-Language", language())
        if (original.url.host == PLACEHOLDER_HOST) {
            val base =
                runBlocking { server.url.first() }?.toHttpUrlOrNull()
                    ?: throw IOException("No server configured")
            request.url(
                base
                    .newBuilder()
                    .addEncodedPathSegments(original.url.encodedPath.removePrefix("/"))
                    .encodedQuery(original.url.encodedQuery)
                    .build(),
            )
            val token = runBlocking { tokens.current() }?.accessToken
            if (token != null && !original.url.encodedPath.startsWith("/api/v1/auth/")) {
                request.header("Authorization", "Bearer $token")
            }
        }
        return chain.proceed(request.build())
    }

    private companion object {
        val PLACEHOLDER_HOST = PLACEHOLDER_BASE.toHttpUrlOrNull()!!.host
    }
}

/** On 401, rotates the tokens once and retries; signs out if the refresh token is no longer valid. */
@Singleton
class TokenRefresher
    @Inject
    constructor(
        private val tokens: TokenStore,
        private val api: Provider<Api>,
    ) : Authenticator {
        private val mutex = Mutex()

        override fun authenticate(
            route: Route?,
            response: Response,
        ): Request? {
            val sent = response.request.header("Authorization")?.removePrefix("Bearer ") ?: return null
            if (response.priorResponse != null) return null
            val token = runBlocking { refresh(sent) } ?: return null
            return response.request
                .newBuilder()
                .header("Authorization", "Bearer $token")
                .build()
        }

        /** A fresh access token; concurrent callers share one refresh. */
        suspend fun refresh(rejected: String): String? =
            mutex.withLock {
                val session = tokens.current() ?: return null
                if (session.accessToken != rejected) return session.accessToken
                try {
                    val auth = api.get().refresh(RefreshRequest(session.refreshToken))
                    tokens.save(auth.toSession())
                    auth.accessToken
                } catch (e: HttpException) {
                    if (e.code() == HTTP_UNAUTHORIZED) tokens.clear()
                    null
                } catch (ignored: IOException) {
                    null
                }
            }

        private companion object {
            const val HTTP_UNAUTHORIZED = 401
        }
    }

fun AuthResponse.toSession() = Session(accessToken, refreshToken, user.userId, user.displayName)

fun httpClient(
    server: ServerStore,
    tokens: TokenStore,
    refresher: Authenticator,
    language: () -> String = ::appLanguage,
): OkHttpClient =
    OkHttpClient
        .Builder()
        .addInterceptor(ServerInterceptor(server, tokens, language))
        .authenticator(refresher)
        .build()

fun createApi(client: OkHttpClient): Api =
    Retrofit
        .Builder()
        .baseUrl(PLACEHOLDER_BASE)
        .client(client)
        .addConverterFactory(json.asConverterFactory("application/json".toMediaType()))
        .build()
        .create(Api::class.java)

@Module
@InstallIn(SingletonComponent::class)
abstract class StorageModule {
    @Binds
    abstract fun serverStore(store: DataStoreServerStore): ServerStore

    @Binds
    abstract fun tokenStore(store: KeystoreTokenStore): TokenStore
}

@Module
@InstallIn(SingletonComponent::class)
object NetworkModule {
    @Provides
    @Singleton
    fun okHttp(
        server: ServerStore,
        tokens: TokenStore,
        refresher: TokenRefresher,
    ): OkHttpClient = httpClient(server, tokens, refresher)

    @Provides
    @Singleton
    fun api(client: OkHttpClient): Api = createApi(client)
}
