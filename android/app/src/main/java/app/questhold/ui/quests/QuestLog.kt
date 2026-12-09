// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import android.content.Context
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.ElevatedCard
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExtendedFloatingActionButton
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.SegmentedButton
import androidx.compose.material3.SegmentedButtonDefaults
import androidx.compose.material3.SingleChoiceSegmentedButtonRow
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.core.content.edit
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.LifecycleEventEffect
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Me
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.QuestItem
import app.questhold.data.QuestRepository
import app.questhold.notify.canNotify
import app.questhold.ui.ErrorText
import app.questhold.ui.LocalFeatures
import app.questhold.ui.UiError
import app.questhold.ui.difficultyName
import app.questhold.ui.error
import app.questhold.ui.formatDue
import app.questhold.ui.isOverdue
import app.questhold.ui.profile.NotificationPermissionCard
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class QuestLogFilter(
    val done: Boolean = false,
    val onlyMine: Boolean = false,
    /** Hides quests outside their time window. */
    val onlyNow: Boolean = false,
)

data class QuestLogState(
    val filter: QuestLogFilter = QuestLogFilter(),
    val items: List<QuestItem> = emptyList(),
    /** Member names by user id, for assignees. */
    val names: Map<String, String> = emptyMap(),
    val refreshing: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class QuestLogViewModel
    @Inject
    constructor(
        private val quests: QuestRepository,
        party: PartyRepository,
    ) : ViewModel() {
        private val filter = MutableStateFlow(QuestLogFilter())
        private val status = MutableStateFlow(QuestLogState())
        private val me = MutableStateFlow<String?>(null)

        val state =
            combine(filter, quests.open, quests.completed, party.party, status) { filter, open, done, party, status ->
                val list = if (filter.done) done else open
                status.copy(
                    filter = filter,
                    items =
                        list.filter {
                            (!filter.onlyMine || it.quest.assigneeId in listOf(null, me.value)) &&
                                (!filter.onlyNow || it.quest.inWindow)
                        },
                    names = party?.members.orEmpty().associate { it.userId to it.displayName },
                )
            }.stateIn(viewModelScope, SharingStarted.WhileSubscribed(STOP_TIMEOUT), QuestLogState())

        fun setUser(id: String) {
            me.value = id
        }

        fun setFilter(change: (QuestLogFilter) -> QuestLogFilter) = filter.update(change)

        fun refresh() {
            status.update { it.copy(refreshing = true) }
            viewModelScope.launch {
                val result = quests.refresh()
                // Offline is fine here: the cached quests stay visible.
                val error = result.takeIf { it !is Outcome.Offline }?.error()
                status.update { it.copy(refreshing = false, error = error) }
            }
        }
    }

const val STOP_TIMEOUT = 5_000L

@Composable
fun QuestLogTab(
    me: Me,
    openQuest: (String) -> Unit,
    newQuest: () -> Unit,
    viewModel: QuestLogViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    LaunchedEffect(me.userId) { viewModel.setUser(me.userId) }
    QuestLogContent(
        state = state,
        onFilter = viewModel::setFilter,
        onRefresh = viewModel::refresh,
        onOpen = openQuest,
        onNew = newQuest,
    )
}

/** The quest log without a ViewModel, so UI tests can drive it directly. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun QuestLogContent(
    state: QuestLogState,
    onFilter: ((QuestLogFilter) -> QuestLogFilter) -> Unit,
    onRefresh: () -> Unit,
    onOpen: (String) -> Unit,
    onNew: () -> Unit,
) {
    Scaffold(
        floatingActionButton = {
            ExtendedFloatingActionButton(onClick = onNew) { Text(stringResource(R.string.quest_new)) }
        },
    ) { padding ->
        PullToRefreshBox(
            isRefreshing = state.refreshing,
            onRefresh = onRefresh,
            modifier = Modifier.fillMaxSize().padding(padding),
        ) {
            LazyColumn(
                contentPadding = PaddingValues(16.dp, 16.dp, 16.dp, 96.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                item { PermissionPrompt() }
                item { Filters(state.filter, onFilter) }
                item { ErrorText(state.error) }
                if (state.items.isEmpty()) {
                    item {
                        Text(
                            stringResource(
                                if (state.filter.done) R.string.quests_none_done else R.string.quests_none_open,
                            ),
                            style = MaterialTheme.typography.bodyLarge,
                        )
                    }
                }
                items(state.items, key = { it.quest.id }) { item ->
                    QuestCard(item, state.names, onClick = { onOpen(item.quest.id) })
                }
            }
        }
    }
}

@Composable
private fun Filters(
    filter: QuestLogFilter,
    onFilter: ((QuestLogFilter) -> QuestLogFilter) -> Unit,
) {
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        SingleChoiceSegmentedButtonRow(Modifier.fillMaxWidth()) {
            listOf(false to R.string.quests_open, true to R.string.quests_done).forEachIndexed { index, (done, label) ->
                SegmentedButton(
                    selected = filter.done == done,
                    onClick = { onFilter { it.copy(done = done) } },
                    shape = SegmentedButtonDefaults.itemShape(index, 2),
                ) { Text(stringResource(label)) }
            }
        }
        FilterChip(
            selected = filter.onlyMine,
            onClick = { onFilter { it.copy(onlyMine = !it.onlyMine) } },
            label = { Text(stringResource(R.string.quests_mine)) },
        )
        FilterChip(
            selected = filter.onlyNow,
            onClick = { onFilter { it.copy(onlyNow = !it.onlyNow) } },
            label = { Text(stringResource(R.string.quests_now)) },
        )
    }
}

@Composable
private fun QuestCard(
    item: QuestItem,
    names: Map<String, String>,
    onClick: () -> Unit,
) {
    val quest = item.quest
    ElevatedCard(onClick = onClick, modifier = Modifier.fillMaxWidth()) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Text(quest.displayTitle, style = MaterialTheme.typography.titleMedium)
            if (quest.story != null && quest.story.title != quest.title) {
                Text(
                    stringResource(R.string.quest_chore, quest.title),
                    style = MaterialTheme.typography.bodyMedium,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
            }
            Row(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(stringResource(difficultyName(quest.difficulty)), style = MaterialTheme.typography.labelLarge)
                Text(stringResource(R.string.xp_amount, quest.xpAward), style = MaterialTheme.typography.labelLarge)
                quest.recurrence?.let {
                    Text(stringResource(R.string.quest_streak, it.streak), style = MaterialTheme.typography.labelLarge)
                }
                val features = LocalFeatures.current
                if (quest.bounty.total > 0 && features.gold) {
                    Text(
                        stringResource(R.string.gold_short, quest.bounty.total),
                        style = MaterialTheme.typography.labelLarge,
                    )
                }
                if (quest.cursedAt != null && features.curses) {
                    Text(
                        stringResource(R.string.quest_cursed_short),
                        style = MaterialTheme.typography.labelLarge,
                        color = MaterialTheme.colorScheme.error,
                    )
                }
            }
            val assignee = quest.assigneeId?.let { names[it] } ?: stringResource(R.string.quest_everyone)
            val due = formatDue(quest)
            Text(
                if (due == null) assignee else stringResource(R.string.quest_due_for, due, assignee),
                style = MaterialTheme.typography.bodySmall,
                color =
                    if (isOverdue(
                            quest,
                        )
                    ) {
                        MaterialTheme.colorScheme.error
                    } else {
                        MaterialTheme.colorScheme.onSurfaceVariant
                    },
            )
            if (item.pendingSync) {
                Text(stringResource(R.string.quest_pending_sync), style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

/** Asks once, in friendly words, for the notification permission; "Not now" is remembered. */
@Composable
private fun PermissionPrompt() {
    val context = LocalContext.current
    val prefs = remember { context.getSharedPreferences("ui", Context.MODE_PRIVATE) }
    var dismissed by remember { mutableStateOf(prefs.getBoolean(PERMISSION_DISMISSED, false)) }
    var allowed by remember { mutableStateOf(canNotify(context)) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { allowed = canNotify(context) }
    if (allowed || dismissed) return
    NotificationPermissionCard(onDismiss = {
        prefs.edit { putBoolean(PERMISSION_DISMISSED, true) }
        dismissed = true
    })
}

private const val PERMISSION_DISMISSED = "notification_prompt_dismissed"
