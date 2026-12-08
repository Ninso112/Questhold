// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import android.content.Context
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.map
import okhttp3.HttpUrl
import okhttp3.HttpUrl.Companion.toHttpUrlOrNull
import javax.inject.Inject
import javax.inject.Singleton

private val Context.settings by preferencesDataStore("settings")

/** The self-hosted server the app talks to, chosen on first start. */
interface ServerStore {
    /** Base URL ending in `/`, or null before setup. */
    val url: Flow<String?>

    suspend fun save(url: String)
}

@Singleton
class DataStoreServerStore
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
    ) : ServerStore {
        private val key = stringPreferencesKey("server_url")

        override val url: Flow<String?> = context.settings.data.map { it[key] }

        override suspend fun save(url: String) {
            context.settings.edit { it[key] = url }
        }
    }

/**
 * Turns what the user typed into a base URL ending in `/`: adds `https://` if no scheme is given
 * and drops a trailing `/api/v1`. Plain HTTP only when [allowHttp] (debug builds). Null if invalid.
 */
fun normalizeServerUrl(
    input: String,
    allowHttp: Boolean,
): HttpUrl? {
    val text = input.trim().trimEnd('/').removeSuffix("/api/v1")
    if (text.isEmpty() || text.any { it.isWhitespace() }) return null
    val withScheme = if ("://" in text) text else "https://$text"
    val url = "$withScheme/".toHttpUrlOrNull() ?: return null
    return url.takeIf { it.isHttps || allowHttp }
}
