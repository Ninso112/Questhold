// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.notify

import android.content.Context
import androidx.hilt.work.HiltWorker
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.ExistingWorkPolicy
import androidx.work.NetworkType
import androidx.work.OneTimeWorkRequestBuilder
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import androidx.work.workDataOf
import app.questhold.BuildConfig
import app.questhold.data.Api
import app.questhold.data.CacheDao
import app.questhold.data.CacheEntry
import app.questhold.data.DeviceRegistration
import app.questhold.data.Outcome
import app.questhold.data.ServerStore
import app.questhold.data.outcome
import com.google.firebase.FirebaseApp
import com.google.firebase.FirebaseOptions
import com.google.firebase.messaging.FirebaseMessaging
import com.google.firebase.messaging.FirebaseMessagingService
import com.google.firebase.messaging.RemoteMessage
import dagger.Binds
import dagger.Module
import dagger.assisted.Assisted
import dagger.assisted.AssistedInject
import dagger.hilt.InstallIn
import dagger.hilt.android.AndroidEntryPoint
import dagger.hilt.android.qualifiers.ApplicationContext
import dagger.hilt.components.SingletonComponent
import kotlinx.coroutines.flow.Flow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.suspendCancellableCoroutine
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton
import kotlin.coroutines.resume

/** A push token for this device, or null when it cannot receive pushes (no Firebase, no Play services). */
fun interface PushTokens {
    suspend fun token(): String?
}

/** Firebase is set up from the build's google-services.json; builds without one simply poll. */
fun initFirebase(context: Context) {
    if (BuildConfig.FIREBASE_APP_ID.isEmpty() || FirebaseApp.getApps(context).isNotEmpty()) return
    val options =
        FirebaseOptions
            .Builder()
            .setApplicationId(BuildConfig.FIREBASE_APP_ID)
            .setApiKey(BuildConfig.FIREBASE_API_KEY)
            .setProjectId(BuildConfig.FIREBASE_PROJECT_ID)
            .setGcmSenderId(BuildConfig.FIREBASE_SENDER_ID)
            .build()
    FirebaseApp.initializeApp(context, options)
}

class FirebaseTokens
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
    ) : PushTokens {
        override suspend fun token(): String? {
            if (FirebaseApp.getApps(context).isEmpty()) return null
            return suspendCancellableCoroutine { continuation ->
                // Without Play services the task fails: that is the polling case, not an error.
                FirebaseMessaging.getInstance().token.addOnCompleteListener { task ->
                    continuation.resume(if (task.isSuccessful) task.result else null)
                }
            }
        }
    }

private const val DEVICE_KEY = "device"

/** Registers this device for pushes if both the device and the server can do them. */
@Singleton
class PushRegistration
    @Inject
    constructor(
        private val api: Api,
        private val server: ServerStore,
        private val dao: CacheDao,
        private val tokens: PushTokens,
    ) {
        /** True while pushes reach this device; else the app polls. */
        val active: Flow<Boolean> = dao.entry(DEVICE_KEY).map { it != null }

        suspend fun register(): Boolean {
            val url = server.url.first() ?: return false
            val meta = outcome { api.meta(url.trimEnd('/') + "/api/v1/meta") }
            val token = if (meta is Outcome.Ok && "fcm" in meta.value.pushProviders) tokens.token() else null
            if (token == null) {
                dao.deleteEntry(DEVICE_KEY)
                return false
            }
            return when (val device = outcome { api.registerDevice(DeviceRegistration("fcm", token)) }) {
                is Outcome.Ok -> {
                    dao.putEntry(CacheEntry(DEVICE_KEY, device.value.id))
                    true
                }
                // Offline: keep the last state, pushes still arrive if they did before.
                else -> dao.entry(DEVICE_KEY).first() != null
            }
        }
    }

/** Checks for news in the background: right away after a push, or periodically when polling. */
@HiltWorker
class NotifyWorker
    @AssistedInject
    constructor(
        @Assisted context: Context,
        @Assisted params: WorkerParameters,
        private val notifier: Notifier,
        private val push: PushRegistration,
    ) : CoroutineWorker(context, params) {
        override suspend fun doWork(): Result {
            if (inputData.getBoolean(REGISTER, false)) push.register()
            return if (notifier.check(post = true) is Outcome.Offline) Result.retry() else Result.success()
        }

        companion object {
            const val REGISTER = "register"
        }
    }

@Singleton
class NotifyScheduler
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
    ) {
        private val online = Constraints.Builder().setRequiredNetworkType(NetworkType.CONNECTED).build()

        fun checkNow(register: Boolean = false) {
            val request =
                OneTimeWorkRequestBuilder<NotifyWorker>()
                    .setConstraints(online)
                    .setInputData(workDataOf(NotifyWorker.REGISTER to register))
                    .build()
            WorkManager
                .getInstance(
                    context,
                ).enqueueUniqueWork("notify-now", ExistingWorkPolicy.APPEND_OR_REPLACE, request)
        }

        /** Polls often without pushes; with pushes rarely, as a safety net for missed ones. */
        fun poll(pushActive: Boolean) {
            val minutes = if (pushActive) PUSH_SAFETY_MINUTES else POLL_MINUTES
            val request =
                PeriodicWorkRequestBuilder<NotifyWorker>(minutes, TimeUnit.MINUTES)
                    .setConstraints(online)
                    .build()
            WorkManager
                .getInstance(
                    context,
                ).enqueueUniquePeriodicWork("notify-poll", ExistingPeriodicWorkPolicy.UPDATE, request)
        }

        private companion object {
            const val POLL_MINUTES = 30L
            const val PUSH_SAFETY_MINUTES = 6 * 60L
        }
    }

/** A push only says "something changed": fetch and show it like a poll would. */
@AndroidEntryPoint
class PushService : FirebaseMessagingService() {
    @Inject lateinit var scheduler: NotifyScheduler

    override fun onMessageReceived(message: RemoteMessage) = scheduler.checkNow()

    override fun onNewToken(token: String) = scheduler.checkNow(register = true)
}

@Module
@InstallIn(SingletonComponent::class)
abstract class PushModule {
    @Binds
    abstract fun tokens(tokens: FirebaseTokens): PushTokens
}
