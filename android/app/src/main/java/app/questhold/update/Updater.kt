// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.update

import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.content.pm.PackageInstaller
import android.os.Build
import android.util.Log
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.edit
import androidx.hilt.work.HiltWorker
import androidx.work.Constraints
import androidx.work.CoroutineWorker
import androidx.work.ExistingPeriodicWorkPolicy
import androidx.work.NetworkType
import androidx.work.PeriodicWorkRequestBuilder
import androidx.work.WorkManager
import androidx.work.WorkerParameters
import app.questhold.BuildConfig
import app.questhold.R
import app.questhold.data.json
import app.questhold.notify.Channel
import app.questhold.notify.canNotify
import app.questhold.notify.localized
import app.questhold.notify.show
import dagger.assisted.Assisted
import dagger.assisted.AssistedInject
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.withContext
import kotlinx.serialization.SerializationException
import okhttp3.OkHttpClient
import okhttp3.Request
import java.io.File
import java.io.IOException
import java.security.MessageDigest
import java.util.concurrent.TimeUnit
import javax.inject.Inject
import javax.inject.Singleton

/** What the updater is doing; the UI shows it, errors stay quiet unless the user asked. */
sealed interface UpdateState {
    data object Idle : UpdateState

    data object Checking : UpdateState

    data object UpToDate : UpdateState

    /** [asked]: the user checked by hand, so it is shown even if they postponed this version. */
    data class Available(
        val update: Update,
        val asked: Boolean,
    ) : UpdateState

    data class Downloading(
        val update: Update,
        val progress: Float,
    ) : UpdateState

    data class Ready(
        val update: Update,
        val file: File,
    ) : UpdateState

    /** No network, GitHub rate limit, bad checksum, refused install: try again later. */
    data class Failed(
        val reason: Reason,
    ) : UpdateState

    enum class Reason { Network, Checksum, Install }
}

/** The user's update preferences, kept on the device. */
class UpdatePrefs(
    context: Context,
) {
    private val prefs = context.getSharedPreferences("updates", Context.MODE_PRIVATE)

    var autoCheck: Boolean
        get() = prefs.getBoolean("auto_check", true)
        set(value) = prefs.edit { putBoolean("auto_check", value) }

    var channel: UpdateChannel
        get() = UpdateChannel.valueOf(prefs.getString("channel", null) ?: UpdateChannel.Stable.name)
        set(value) = prefs.edit { putString("channel", value.name) }

    var wifiOnly: Boolean
        get() = prefs.getBoolean("wifi_only", true)
        set(value) = prefs.edit { putBoolean("wifi_only", value) }

    var autoDownload: Boolean
        get() = prefs.getBoolean("auto_download", false)
        set(value) = prefs.edit { putBoolean("auto_download", value) }

    var lastCheck: Long
        get() = prefs.getLong("last_check", 0)
        set(value) = prefs.edit { putLong("last_check", value) }

    /** The version the user postponed: not offered again on its own until a newer one appears. */
    var dismissedCode: Int
        get() = prefs.getInt("dismissed", 0)
        set(value) = prefs.edit { putInt("dismissed", value) }
}

/** Checks GitHub releases, downloads and verifies the APK, and hands it to the package installer. */
@Singleton
class Updater
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
    ) {
        val prefs = UpdatePrefs(context)

        // GitHub and its download hosts, not the Questhold server: a client without its auth.
        private val http =
            OkHttpClient
                .Builder()
                .connectTimeout(TIMEOUT_SECONDS, TimeUnit.SECONDS)
                .readTimeout(TIMEOUT_SECONDS, TimeUnit.SECONDS)
                .build()

        private val mutableState = MutableStateFlow<UpdateState>(UpdateState.Idle)
        val state: StateFlow<UpdateState> = mutableState.asStateFlow()

        /** Updates only exist for release builds: debug builds carry another signature. */
        val enabled get() = BuildConfig.UPDATES_ENABLED

        /** On app start: at most every few hours, and only if the user wants it. */
        suspend fun checkIfDue() {
            if (enabled && prefs.autoCheck && System.currentTimeMillis() - prefs.lastCheck > CHECK_INTERVAL_MS) check()
        }

        suspend fun check(asked: Boolean = false): Update? {
            if (!enabled) return null
            mutableState.value = UpdateState.Checking
            val update =
                try {
                    fetch(prefs.channel)?.updateFor(BuildConfig.VERSION_CODE)
                } catch (e: IOException) {
                    Log.w(TAG, "update check failed", e)
                    mutableState.value = UpdateState.Failed(UpdateState.Reason.Network)
                    return null
                } catch (e: SerializationException) {
                    Log.w(TAG, "unexpected release format", e)
                    mutableState.value = UpdateState.Failed(UpdateState.Reason.Network)
                    return null
                }
            prefs.lastCheck = System.currentTimeMillis()
            mutableState.value = update?.let { UpdateState.Available(it, asked) } ?: UpdateState.UpToDate
            return update
        }

        private suspend fun fetch(channel: UpdateChannel): Release? {
            val path = if (channel == UpdateChannel.Nightly) "tags/$NIGHTLY_TAG" else "latest"
            val body = get("https://api.github.com/repos/${BuildConfig.UPDATE_REPO}/releases/$path") ?: return null
            return json.decodeFromString<Release>(body)
        }

        /** The body of a GET, null for 404 (no such release yet); other failures throw. */
        private suspend fun get(url: String): String? =
            withContext(Dispatchers.IO) {
                val request =
                    Request
                        .Builder()
                        .url(url)
                        .header("Accept", "application/vnd.github+json")
                        .build()
                http.newCall(request).execute().use { response ->
                    when {
                        response.code == HTTP_NOT_FOUND -> null
                        !response.isSuccessful -> throw IOException("HTTP ${response.code}")
                        else -> response.body.string()
                    }
                }
            }

        /** Downloads the APK and checks it against the release's SHA256SUMS before anything else. */
        suspend fun download(update: Update): File? {
            mutableState.value = UpdateState.Downloading(update, 0f)
            val file = File(File(context.cacheDir, "updates").apply { mkdirs() }, update.apk.name)
            return try {
                val expected =
                    get(update.checksums.url)?.let { checksumOf(it, update.apk.name) }
                        ?: throw ChecksumException()
                val actual = fetchTo(update, file)
                if (actual != expected) throw ChecksumException()
                mutableState.value = UpdateState.Ready(update, file)
                notifyProgress(context, update, null)
                file
            } catch (e: IOException) {
                file.delete()
                notifyProgress(context, update, null)
                mutableState.value =
                    UpdateState.Failed(
                        if (e is ChecksumException) UpdateState.Reason.Checksum else UpdateState.Reason.Network,
                    )
                null
            }
        }

        private suspend fun fetchTo(
            update: Update,
            file: File,
        ): String =
            withContext(Dispatchers.IO) {
                val digest = MessageDigest.getInstance("SHA-256")
                http.newCall(Request.Builder().url(update.apk.url).build()).execute().use { response ->
                    if (!response.isSuccessful) throw IOException("HTTP ${response.code}")
                    val total = response.body.contentLength().takeIf { it > 0 } ?: update.apk.size
                    response.body.byteStream().use { input ->
                        file.outputStream().use { output ->
                            val buffer = ByteArray(BUFFER)
                            var done = 0L
                            var shown = -1
                            while (true) {
                                val read = input.read(buffer)
                                if (read < 0) break
                                output.write(buffer, 0, read)
                                digest.update(buffer, 0, read)
                                done += read
                                val percent = if (total > 0) (done * PERCENT / total).toInt() else 0
                                if (percent != shown) {
                                    shown = percent
                                    mutableState.value = UpdateState.Downloading(update, percent / PERCENT.toFloat())
                                    notifyProgress(context, update, percent)
                                }
                            }
                        }
                    }
                }
                digest.digest().joinToString("") { "%02x".format(it) }
            }

        /** Whether Android lets Questhold install APKs; the user grants it once in the settings. */
        fun canInstall() = context.packageManager.canRequestPackageInstalls()

        /**
         * Installs through a PackageInstaller session. From Android 12 on, updates may go through
         * without a confirmation once Questhold installed itself before; otherwise Android asks.
         */
        suspend fun install(file: File) =
            withContext(Dispatchers.IO) {
                val installer = context.packageManager.packageInstaller
                val params = PackageInstaller.SessionParams(PackageInstaller.SessionParams.MODE_FULL_INSTALL)
                params.setAppPackageName(context.packageName)
                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    params.setRequireUserAction(PackageInstaller.SessionParams.USER_ACTION_NOT_REQUIRED)
                }
                try {
                    val id = installer.createSession(params)
                    installer.openSession(id).use { session ->
                        session.openWrite("questhold.apk", 0, file.length()).use { out ->
                            file.inputStream().use { it.copyTo(out) }
                            session.fsync(out)
                        }
                        val callback =
                            PendingIntent.getBroadcast(
                                context,
                                id,
                                Intent(context, InstallReceiver::class.java),
                                PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_MUTABLE,
                            )
                        session.commit(callback.intentSender)
                    }
                } catch (e: IOException) {
                    Log.w(TAG, "install failed", e)
                    mutableState.value = UpdateState.Failed(UpdateState.Reason.Install)
                } catch (e: SecurityException) {
                    Log.w(TAG, "install refused", e)
                    mutableState.value = UpdateState.Failed(UpdateState.Reason.Install)
                }
            }

        /** "Later": this version is not offered again on its own. */
        fun postpone(update: Update) {
            prefs.dismissedCode = update.versionCode
            mutableState.value = UpdateState.Idle
        }

        fun reset() {
            mutableState.value = UpdateState.Idle
        }

        /** (Re)schedules the background check after a settings change. */
        fun schedule() {
            val work = WorkManager.getInstance(context)
            if (!enabled || !prefs.autoCheck) {
                work.cancelUniqueWork(WORK)
                return
            }
            val network = if (prefs.wifiOnly) NetworkType.UNMETERED else NetworkType.CONNECTED
            val request =
                PeriodicWorkRequestBuilder<UpdateWorker>(WORK_HOURS, TimeUnit.HOURS)
                    .setConstraints(Constraints.Builder().setRequiredNetworkType(network).build())
                    .build()
            work.enqueueUniquePeriodicWork(WORK, ExistingPeriodicWorkPolicy.UPDATE, request)
        }

        private class ChecksumException : IOException()

        private companion object {
            const val CHECK_INTERVAL_MS = 6 * 60 * 60 * 1000L
            const val WORK = "update-check"
            const val WORK_HOURS = 12L
            const val TIMEOUT_SECONDS = 30L
            const val HTTP_NOT_FOUND = 404
            const val BUFFER = 64 * 1024
            const val PERCENT = 100
        }
    }

/** The notification while downloading; null removes it. */
private fun notifyProgress(
    context: Context,
    update: Update,
    percent: Int?,
) {
    val manager = NotificationManagerCompat.from(context)
    if (percent == null) {
        manager.cancel(PROGRESS_TAG, 0)
        return
    }
    if (!canNotify(context)) return
    val res = context.localized().resources
    val notification =
        NotificationCompat
            .Builder(context, Channel.Updates.id)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(res.getString(R.string.update_downloading, update.versionName))
            .setProgress(PROGRESS_MAX, percent, false)
            .setOngoing(true)
            .setOnlyAlertOnce(true)
            .build()
    try {
        manager.notify(PROGRESS_TAG, 0, notification)
    } catch (ignored: SecurityException) {
        // The permission was revoked in between.
    }
}

private const val PROGRESS_TAG = "update-progress"
private const val PROGRESS_MAX = 100
private const val TAG = "Updater"

/** Checks in the background; tells the user, and downloads too if they want that. */
@HiltWorker
class UpdateWorker
    @AssistedInject
    constructor(
        @Assisted context: Context,
        @Assisted params: WorkerParameters,
        private val updater: Updater,
    ) : CoroutineWorker(context, params) {
        override suspend fun doWork(): Result {
            val update = updater.check() ?: return Result.success()
            if (update.versionCode <= updater.prefs.dismissedCode) return Result.success()
            val ready = updater.prefs.autoDownload && updater.download(update) != null
            val res = applicationContext.localized().resources
            show(
                applicationContext,
                Channel.Updates,
                "update",
                res.getString(
                    if (ready) R.string.update_ready_title else R.string.update_available_title,
                    update.versionName,
                ),
                res.getString(R.string.update_tap_to_install),
            )
            return Result.success()
        }
    }

/** The installer's answer: asks the user if Android wants a confirmation, reports failures. */
class InstallReceiver : BroadcastReceiver() {
    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        when (intent.getIntExtra(PackageInstaller.EXTRA_STATUS, PackageInstaller.STATUS_FAILURE)) {
            PackageInstaller.STATUS_PENDING_USER_ACTION -> {
                val confirm =
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                        intent.getParcelableExtra(Intent.EXTRA_INTENT, Intent::class.java)
                    } else {
                        @Suppress("DEPRECATION")
                        intent.getParcelableExtra(Intent.EXTRA_INTENT)
                    }
                confirm?.let { context.startActivity(it.addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)) }
            }
            PackageInstaller.STATUS_SUCCESS -> Unit // Android restarts the app.
            else ->
                // Aborted by the user, or a signature mismatch (e.g. a debug build): say so quietly.
                show(
                    context,
                    Channel.Updates,
                    "update",
                    context.localized().resources.getString(R.string.update_failed),
                    intent.getStringExtra(PackageInstaller.EXTRA_STATUS_MESSAGE).orEmpty(),
                )
        }
    }
}
