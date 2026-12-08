// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.notify

import android.app.AlarmManager
import android.app.PendingIntent
import android.content.BroadcastReceiver
import android.content.Context
import android.content.Intent
import android.os.Build
import app.questhold.R
import app.questhold.data.CacheDao
import app.questhold.data.CacheEntry
import app.questhold.data.Me
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestRepository
import app.questhold.data.json
import dagger.hilt.android.AndroidEntryPoint
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneId
import javax.inject.Inject
import javax.inject.Singleton

private const val SCHEDULED_KEY = "reminders"
private const val EXTRA_QUEST = "quest_id"

/** Quests with only a date are due "today": remind in the morning. */
private val DATE_ONLY_REMINDER: LocalTime = LocalTime.of(9, 0)

/** When to remind of [quest], or null if it has no due date. */
fun reminderAt(
    quest: Quest,
    zone: ZoneId,
): Instant? {
    val date = quest.dueDate?.let(LocalDate::parse) ?: return null
    return if (quest.dueTime != null && quest.dueAt != null) {
        Instant.parse(quest.dueAt)
    } else {
        date.atTime(DATE_ONLY_REMINDER).atZone(zone).toInstant()
    }
}

/**
 * Local reminders at each due time, scheduled on the device (no push needed, works offline).
 * Exact alarms when the user allows them, else inexact ones that Doze may delay a little.
 */
@Singleton
class Reminders
    @Inject
    constructor(
        @ApplicationContext private val context: Context,
        private val dao: CacheDao,
    ) {
        private val alarms = context.getSystemService(AlarmManager::class.java)

        fun exactAllowed(): Boolean = Build.VERSION.SDK_INT < Build.VERSION_CODES.S || alarms.canScheduleExactAlarms()

        suspend fun schedule(
            me: Me,
            open: List<Quest>,
        ) {
            val previous =
                dao
                    .entry(SCHEDULED_KEY)
                    .first()
                    ?.let { json.decodeFromString<List<String>>(it.json) }
                    .orEmpty()
            previous.forEach { cancel(it) }
            val now = Instant.now()
            val zone = ZoneId.systemDefault()
            val due =
                if (!me.notifications.reminders) {
                    emptyList()
                } else {
                    open
                        .filter { it.assigneeId == null || it.assigneeId == me.userId }
                        .mapNotNull { quest -> reminderAt(quest, zone)?.takeIf { it > now }?.let { quest.id to it } }
                }
            for ((id, at) in due) {
                val intent = pending(id, PendingIntent.FLAG_UPDATE_CURRENT) ?: continue
                if (exactAllowed()) {
                    alarms.setExactAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at.toEpochMilli(), intent)
                } else {
                    alarms.setAndAllowWhileIdle(AlarmManager.RTC_WAKEUP, at.toEpochMilli(), intent)
                }
            }
            dao.putEntry(CacheEntry(SCHEDULED_KEY, json.encodeToString(due.map { it.first })))
        }

        private fun cancel(id: String) {
            pending(id, PendingIntent.FLAG_NO_CREATE)?.let(alarms::cancel)
        }

        private fun pending(
            id: String,
            flags: Int,
        ): PendingIntent? =
            PendingIntent.getBroadcast(
                context,
                id.hashCode(),
                Intent(context, ReminderReceiver::class.java).putExtra(EXTRA_QUEST, id),
                flags or PendingIntent.FLAG_IMMUTABLE,
            )
    }

/** Shows the reminder, unless the quest is done or gone by now (or the user signed out). */
@AndroidEntryPoint
class ReminderReceiver : BroadcastReceiver() {
    @Inject lateinit var quests: QuestRepository

    @Inject lateinit var party: PartyRepository

    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        val id = intent.getStringExtra(EXTRA_QUEST) ?: return
        val result = goAsync()
        CoroutineScope(Dispatchers.IO).launch {
            try {
                val quest = quests.quest(id).first()?.quest
                val wanted =
                    party.me
                        .first()
                        ?.notifications
                        ?.reminders == true
                if (quest != null && quest.isOpen && wanted) {
                    val res = context.localized().resources
                    show(
                        context,
                        Channel.Reminders,
                        "reminder-$id",
                        res.getString(R.string.notify_reminder_title),
                        quest.displayTitle,
                    )
                }
            } finally {
                result.finish()
            }
        }
    }
}

/** Alarms do not survive a reboot or an app update: schedule them again from the cache. */
@AndroidEntryPoint
class RescheduleReceiver : BroadcastReceiver() {
    @Inject lateinit var quests: QuestRepository

    @Inject lateinit var party: PartyRepository

    @Inject lateinit var reminders: Reminders

    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        if (intent.action != Intent.ACTION_BOOT_COMPLETED && intent.action != Intent.ACTION_MY_PACKAGE_REPLACED) return
        val result = goAsync()
        CoroutineScope(Dispatchers.IO).launch {
            try {
                val me = party.me.first() ?: return@launch
                reminders.schedule(me, quests.open.first().map { it.quest })
            } finally {
                result.finish()
            }
        }
    }
}
