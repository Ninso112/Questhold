// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.widget

import android.app.PendingIntent
import android.appwidget.AppWidgetManager
import android.appwidget.AppWidgetProvider
import android.content.ComponentName
import android.content.Context
import android.content.Intent
import android.view.View
import android.widget.RemoteViews
import app.questhold.MainActivity
import app.questhold.R
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestRepository
import app.questhold.notify.localized
import dagger.hilt.android.AndroidEntryPoint
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.launch
import javax.inject.Inject

const val WIDGET_ROWS = 3

/** The member's next open quests: theirs or nobody's, in their time window, due first (ADR 0018). */
fun widgetQuests(
    open: List<Quest>,
    userId: String,
): List<Quest> =
    open
        .filter { it.isOpen && it.inWindow && (it.assigneeId == null || it.assigneeId == userId) }
        .sortedWith(compareBy(nullsLast()) { q: Quest -> q.dueDate?.let { it + (q.dueTime ?: "99") } })
        .take(WIDGET_ROWS)

/** A home-screen widget with the next quests and a button to complete each, from the app's cache. */
@AndroidEntryPoint
class QuestWidget : AppWidgetProvider() {
    @Inject lateinit var quests: QuestRepository

    @Inject lateinit var party: PartyRepository

    override fun onReceive(
        context: Context,
        intent: Intent,
    ) {
        super.onReceive(context, intent)
        if (intent.action != ACTION_COMPLETE) return
        val id = intent.getStringExtra(EXTRA_QUEST) ?: return
        work {
            val me = party.me.first() ?: return@work
            val quest = quests.quest(id).first()?.quest ?: return@work
            if (quest.isOpen) quests.complete(quest, me.userId, emptyList())
            render(context)
        }
    }

    override fun onUpdate(
        context: Context,
        manager: AppWidgetManager,
        ids: IntArray,
    ) = work { render(context) }

    private fun work(block: suspend () -> Unit) {
        val result = goAsync()
        CoroutineScope(Dispatchers.IO).launch {
            try {
                block()
            } finally {
                result.finish()
            }
        }
    }

    private suspend fun render(context: Context) {
        val manager = AppWidgetManager.getInstance(context)
        val ids = manager.getAppWidgetIds(ComponentName(context, QuestWidget::class.java))
        if (ids.isEmpty()) return
        val me = party.me.first()
        val shown = me?.let { widgetQuests(quests.open.first().map { item -> item.quest }, it.userId) }.orEmpty()
        val res = context.localized().resources
        val views = RemoteViews(context.packageName, R.layout.widget_quests)
        val open =
            PendingIntent.getActivity(
                context,
                0,
                Intent(context, MainActivity::class.java),
                PendingIntent.FLAG_IMMUTABLE,
            )
        views.setOnClickPendingIntent(R.id.widget_title, open)
        views.setTextViewText(R.id.widget_title, res.getString(R.string.widget_title))
        views.setTextViewText(
            R.id.widget_empty,
            res.getString(if (me == null) R.string.widget_signed_out else R.string.widget_empty),
        )
        views.setViewVisibility(R.id.widget_empty, if (shown.isEmpty()) View.VISIBLE else View.GONE)
        ROWS.forEachIndexed { index, (row, title, done) ->
            val quest = shown.getOrNull(index)
            views.setViewVisibility(row, if (quest == null) View.GONE else View.VISIBLE)
            if (quest != null) {
                views.setTextViewText(title, quest.title)
                views.setOnClickPendingIntent(title, open)
                views.setContentDescription(done, res.getString(R.string.widget_complete, quest.title))
                val intent =
                    Intent(context, QuestWidget::class.java)
                        .setAction(ACTION_COMPLETE)
                        .putExtra(EXTRA_QUEST, quest.id)
                views.setOnClickPendingIntent(
                    done,
                    PendingIntent.getBroadcast(
                        context,
                        index + 1,
                        intent,
                        PendingIntent.FLAG_IMMUTABLE or PendingIntent.FLAG_UPDATE_CURRENT,
                    ),
                )
            }
        }
        manager.updateAppWidget(ids, views)
    }

    companion object {
        private const val ACTION_COMPLETE = "app.questhold.widget.COMPLETE"
        private const val EXTRA_QUEST = "quest"
        private val ROWS =
            listOf(
                Triple(R.id.widget_row1, R.id.widget_title1, R.id.widget_done1),
                Triple(R.id.widget_row2, R.id.widget_title2, R.id.widget_done2),
                Triple(R.id.widget_row3, R.id.widget_title3, R.id.widget_done3),
            )

        /** Redraws all widgets, e.g. after the cache changed. */
        fun refresh(context: Context) {
            val ids =
                AppWidgetManager
                    .getInstance(context)
                    .getAppWidgetIds(ComponentName(context, QuestWidget::class.java))
            if (ids.isEmpty()) return
            context.sendBroadcast(
                Intent(context, QuestWidget::class.java)
                    .setAction(AppWidgetManager.ACTION_APPWIDGET_UPDATE)
                    .putExtra(AppWidgetManager.EXTRA_APPWIDGET_IDS, ids),
            )
        }
    }
}
