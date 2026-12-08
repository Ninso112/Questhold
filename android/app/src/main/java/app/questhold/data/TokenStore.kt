// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.data

import android.content.Context
import android.security.keystore.KeyGenParameterSpec
import android.security.keystore.KeyProperties
import android.util.Base64
import androidx.datastore.preferences.core.edit
import androidx.datastore.preferences.core.stringPreferencesKey
import androidx.datastore.preferences.preferencesDataStore
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import java.security.GeneralSecurityException
import java.security.KeyStore
import javax.crypto.Cipher
import javax.crypto.KeyGenerator
import javax.crypto.SecretKey
import javax.crypto.spec.GCMParameterSpec
import javax.inject.Inject
import javax.inject.Singleton

private val Context.session by preferencesDataStore("session")

@Serializable
data class Session(
    val accessToken: String,
    val refreshToken: String,
    val userId: String,
    val displayName: String,
)

/** The signed-in session; null when signed out. */
interface TokenStore {
    val session: Flow<Session?>

    suspend fun current(): Session? = session.first()

    suspend fun save(session: Session)

    suspend fun clear()
}

/** Encrypted with a key in the Android Keystore; unreadable (signed out) if that key is gone. */
@Singleton
class KeystoreTokenStore
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
    ) : TokenStore {
        private val key = stringPreferencesKey("session")

        override val session: Flow<Session?> = context.session.data.map { prefs -> prefs[key]?.let(::decrypt) }

        override suspend fun save(session: Session) {
            val sealed = encrypt(Json.encodeToString(session))
            context.session.edit { it[key] = sealed }
        }

        override suspend fun clear() {
            context.session.edit { it.remove(key) }
        }

        private fun secretKey(): SecretKey {
            val store = KeyStore.getInstance(KEYSTORE).apply { load(null) }
            (store.getKey(ALIAS, null) as? SecretKey)?.let { return it }
            val spec =
                KeyGenParameterSpec
                    .Builder(ALIAS, KeyProperties.PURPOSE_ENCRYPT or KeyProperties.PURPOSE_DECRYPT)
                    .setBlockModes(KeyProperties.BLOCK_MODE_GCM)
                    .setEncryptionPaddings(KeyProperties.ENCRYPTION_PADDING_NONE)
                    .build()
            return KeyGenerator
                .getInstance(KeyProperties.KEY_ALGORITHM_AES, KEYSTORE)
                .apply { init(spec) }
                .generateKey()
        }

        private fun encrypt(plain: String): String {
            val cipher = Cipher.getInstance(TRANSFORMATION).apply { init(Cipher.ENCRYPT_MODE, secretKey()) }
            val sealed = cipher.iv + cipher.doFinal(plain.toByteArray())
            return Base64.encodeToString(sealed, Base64.NO_WRAP)
        }

        private fun decrypt(text: String): Session? =
            try {
                val bytes = Base64.decode(text, Base64.NO_WRAP)
                val cipher = Cipher.getInstance(TRANSFORMATION)
                cipher.init(Cipher.DECRYPT_MODE, secretKey(), GCMParameterSpec(TAG_BITS, bytes, 0, IV_BYTES))
                Json.decodeFromString<Session>(String(cipher.doFinal(bytes, IV_BYTES, bytes.size - IV_BYTES)))
            } catch (ignored: GeneralSecurityException) {
                null
            } catch (ignored: IllegalArgumentException) {
                null
            }

        private companion object {
            const val KEYSTORE = "AndroidKeyStore"
            const val ALIAS = "questhold-session"
            const val TRANSFORMATION = "AES/GCM/NoPadding"
            const val IV_BYTES = 12
            const val TAG_BITS = 128
        }
    }
