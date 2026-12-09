// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.notify

import android.Manifest
import android.app.NotificationChannel
import android.app.NotificationManager
import android.app.PendingIntent
import android.content.Context
import android.content.Intent
import android.content.pm.PackageManager
import android.content.res.Configuration
import android.content.res.Resources
import android.os.Build
import androidx.annotation.StringRes
import androidx.core.app.NotificationCompat
import androidx.core.app.NotificationManagerCompat
import androidx.core.content.ContextCompat
import app.questhold.MainActivity
import app.questhold.R
import app.questhold.data.CacheDao
import app.questhold.data.CacheEntry
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.QuestRepository
import app.questhold.data.appLanguage
import app.questhold.data.json
import app.questhold.ui.feed.describe
import app.questhold.ui.formatDay
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.flow.first
import java.util.Locale
import javax.inject.Inject
import javax.inject.Singleton

/** One Android channel per notification type, so each can also be switched off in the system. */
enum class Channel(
    val id: String,
    @param:StringRes val title: Int,
    @param:StringRes val description: Int,
) {
    Reminders("reminders", R.string.channel_reminders, R.string.channel_reminders_text),
    QuestAssigned("quest_assigned", R.string.channel_quest_assigned, R.string.channel_quest_assigned_text),
    QuestCompleted("quest_completed", R.string.channel_quest_completed, R.string.channel_quest_completed_text),
    LevelUp("level_up", R.string.channel_level_up, R.string.channel_level_up_text),
    Chronicle("chronicle", R.string.channel_chronicle, R.string.channel_chronicle_text),
    Party("party", R.string.channel_party, R.string.channel_party_text),
    Updates("updates", R.string.channel_updates, R.string.channel_updates_text),
}

/** Resources in the app language, also outside activities (workers, receivers). */
fun Context.localized(): Context {
    val config = Configuration(resources.configuration)
    config.setLocale(Locale.forLanguageTag(appLanguage()))
    return createConfigurationContext(config)
}

fun createChannels(context: Context) {
    val res = context.localized().resources
    val manager = context.getSystemService(NotificationManager::class.java)
    manager.createNotificationChannels(
        Channel.entries.map { channel ->
            NotificationChannel(channel.id, res.getString(channel.title), NotificationManager.IMPORTANCE_DEFAULT)
                .apply { description = res.getString(channel.description) }
        },
    )
}

fun canNotify(context: Context): Boolean =
    NotificationManagerCompat.from(context).areNotificationsEnabled() &&
        (
            Build.VERSION.SDK_INT < Build.VERSION_CODES.TIRAMISU ||
                ContextCompat.checkSelfPermission(context, Manifest.permission.POST_NOTIFICATIONS) ==
                PackageManager.PERMISSION_GRANTED
        )

/** Posts a notification that opens the app; does nothing without permission. */
fun show(
    context: Context,
    channel: Channel,
    key: String,
    title: String,
    text: String,
) {
    if (!canNotify(context)) return
    val open =
        PendingIntent.getActivity(
            context,
            0,
            Intent(context, MainActivity::class.java).addFlags(
                Intent.FLAG_ACTIVITY_NEW_TASK or Intent.FLAG_ACTIVITY_CLEAR_TOP,
            ),
            PendingIntent.FLAG_IMMUTABLE,
        )
    val notification =
        NotificationCompat
            .Builder(context, channel.id)
            .setSmallIcon(R.drawable.ic_notification)
            .setContentTitle(title)
            .setContentText(text)
            .setStyle(NotificationCompat.BigTextStyle().bigText(text))
            .setContentIntent(open)
            .setAutoCancel(true)
            .build()
    try {
        NotificationManagerCompat.from(context).notify(key, 0, notification)
    } catch (ignored: SecurityException) {
        // The permission was revoked in between.
    }
}

private const val STATE_KEY = "notify_state"

/**
 * Brings the cache up to date and tells the user what is new: the same path for a push ("something
 * changed") and for polling. Also reschedules the due-date reminders.
 */
@Singleton
class Notifier
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
        private val quests: QuestRepository,
        private val party: PartyRepository,
        private val dao: CacheDao,
        private val reminders: Reminders,
    ) {
        /** [post] false (app in front): the user sees it on screen, only remember it as seen. */
        suspend fun check(post: Boolean): Outcome<Unit> {
            quests.sync()
            val me =
                when (val result = party.refreshMe()) {
                    is Outcome.Ok -> result.value
                    else -> return Outcome.Offline
                }
            if (me.partyId == null) return Outcome.Ok(Unit)
            party.refreshParty()
            party.refreshFeed()
            party.refreshChronicles()
            val open = quests.open.first().map { it.quest }
            reminders.schedule(me, open)

            val state =
                dao.entry(STATE_KEY).first()?.let { json.decodeFromString<NotifyState>(it.json) } ?: NotifyState()
            val (events, next) =
                detect(me, state, open, party.feed.first().orEmpty(), party.chronicles.first().orEmpty())
            dao.putEntry(CacheEntry(STATE_KEY, json.encodeToString(next)))
            if (post) {
                val names =
                    party.party
                        .first()
                        ?.members
                        .orEmpty()
                        .associate { it.userId to it.displayName }
                val res = context.localized().resources
                events.forEach { post(res, it, names) }
            }
            return Outcome.Ok(Unit)
        }

        private fun post(
            res: Resources,
            event: Event,
            names: Map<String, String>,
        ) = when (event) {
            is Event.Assigned ->
                show(
                    context,
                    Channel.QuestAssigned,
                    "quest-" + event.quest.id,
                    res.getString(R.string.notify_assigned_title),
                    event.quest.displayTitle,
                )
            is Event.Completed ->
                show(
                    context,
                    Channel.QuestCompleted,
                    "activity-" + event.activity.id,
                    res.getString(R.string.channel_quest_completed),
                    res.describe(event.activity, names),
                )
            is Event.LevelUp ->
                show(
                    context,
                    Channel.LevelUp,
                    "activity-" + event.activity.id,
                    res.getString(R.string.channel_level_up),
                    res.describe(event.activity, names),
                )
            is Event.ChronicleWritten ->
                show(
                    context,
                    Channel.Chronicle,
                    "chronicle-" + event.chronicle.key,
                    res.getString(
                        R.string.notify_chronicle_title,
                        formatDay(event.chronicle.day, res.configuration.locales[0]),
                    ),
                    event.chronicle.text,
                )
            is Event.Party ->
                show(
                    context,
                    Channel.Party,
                    "activity-" + event.activity.id,
                    res.getString(R.string.channel_party),
                    res.describe(event.activity, names),
                )
        }
    }
