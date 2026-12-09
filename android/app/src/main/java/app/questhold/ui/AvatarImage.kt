// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import android.graphics.BitmapFactory
import android.util.LruCache
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.platform.LocalContext
import app.questhold.data.Api
import app.questhold.data.Outcome
import app.questhold.data.outcome
import dagger.hilt.EntryPoint
import dagger.hilt.InstallIn
import dagger.hilt.android.EntryPointAccessors
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import javax.inject.Inject
import javax.inject.Singleton

private const val CACHED_PICTURES = 32

/** Profile pictures, fetched with the user's token and kept in memory per revision. */
@Singleton
class AvatarLoader
    @Inject
    constructor(
        private val api: Api,
    ) {
        private val cache = LruCache<String, ImageBitmap>(CACHED_PICTURES)

        fun cached(
            id: String,
            rev: Int,
        ): ImageBitmap? = cache.get("$id/$rev")

        suspend fun load(
            id: String,
            rev: Int,
        ): ImageBitmap? {
            cached(id, rev)?.let { return it }
            val picture =
                withContext(Dispatchers.IO) {
                    val bytes = (outcome { api.avatar(id, rev).use { it.bytes() } } as? Outcome.Ok)?.value
                    bytes?.let { BitmapFactory.decodeByteArray(it, 0, it.size)?.asImageBitmap() }
                } ?: return null
            cache.put("$id/$rev", picture)
            return picture
        }
    }

@EntryPoint
@InstallIn(SingletonComponent::class)
interface AvatarEntryPoint {
    fun avatars(): AvatarLoader
}

@Composable
fun rememberAvatar(
    id: String,
    rev: Int,
): ImageBitmap? {
    val context = LocalContext.current.applicationContext
    val loader = remember { EntryPointAccessors.fromApplication(context, AvatarEntryPoint::class.java).avatars() }
    val picture by produceState(loader.cached(id, rev), id, rev) { value = loader.load(id, rev) }
    return picture
}
