// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.feed

import android.content.res.Resources
import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalResources
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Activity
import app.questhold.data.Api
import app.questhold.data.Chronicle
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.ReactionInput
import app.questhold.data.ThanksInput
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.ReadAloud
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.ui.formatDay
import app.questhold.ui.partyTitleName
import app.questhold.ui.quests.STOP_TIMEOUT
import app.questhold.ui.titleName
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive
import java.time.Instant
import javax.inject.Inject

data class Refreshable<T>(
    val value: T,
    val refreshing: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class FeedViewModel
    @Inject
    constructor(
        private val repository: PartyRepository,
        private val api: Api,
    ) : ViewModel() {
        private val status = MutableStateFlow(Refreshable(Unit))
        val me = repository.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)

        fun react(
            id: String,
            emoji: String,
            tip: Int,
        ) = refresh {
            val result = outcome { api.react(id, ReactionInput(emoji, tip)) }
            if (result is Outcome.Ok) {
                if (tip > 0) repository.refreshMe()
                repository.refreshFeed()
            }
            result
        }

        fun thank(
            to: String,
            emoji: String,
            message: String,
        ) = refresh {
            val result = outcome { api.thank(ThanksInput(to, emoji, message)) }
            if (result is Outcome.Ok) repository.refreshFeed()
            result
        }

        val feed =
            combine(repository.feed, repository.party, status) { feed, party, status ->
                Refreshable(
                    feed.orEmpty() to party?.members.orEmpty().associate { it.userId to it.displayName },
                    status.refreshing,
                    status.error,
                )
            }.stateIn(
                viewModelScope,
                SharingStarted.WhileSubscribed(STOP_TIMEOUT),
                Refreshable(
                    emptyList<Activity>() to emptyMap(),
                ),
            )

        val chronicles =
            combine(
                repository.chronicles,
                status,
            ) { list, status -> Refreshable(list.orEmpty(), status.refreshing, status.error) }
                .stateIn(
                    viewModelScope,
                    SharingStarted.WhileSubscribed(STOP_TIMEOUT),
                    Refreshable(emptyList<Chronicle>()),
                )

        fun refreshFeed() = refresh { repository.refreshFeed() }

        fun refreshChronicles() = refresh { repository.refreshChronicles() }

        private fun refresh(call: suspend () -> Outcome<*>) {
            status.update { it.copy(refreshing = true) }
            viewModelScope.launch {
                val result = call()
                status.update { Refreshable(Unit, false, result.takeIf { it !is Outcome.Offline }?.error()) }
            }
        }
    }

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun <T> RefreshList(
    state: Refreshable<*>,
    items: List<T>,
    empty: Int,
    onRefresh: () -> Unit,
    key: (T) -> Any,
    header: @Composable () -> Unit = {},
    row: @Composable (T) -> Unit,
) {
    PullToRefreshBox(isRefreshing = state.refreshing, onRefresh = onRefresh, modifier = Modifier.fillMaxSize()) {
        LazyColumn(contentPadding = PaddingValues(16.dp), verticalArrangement = Arrangement.spacedBy(12.dp)) {
            item {
                ErrorText(state.error)
                header()
            }
            if (items.isEmpty()) item { Text(stringResource(empty), style = MaterialTheme.typography.bodyLarge) }
            items(items, key = key) { row(it) }
        }
    }
}

@Composable
fun FeedTab(viewModel: FeedViewModel = hiltViewModel()) {
    LaunchedEffect(Unit) { viewModel.refreshFeed() }
    val state by viewModel.feed.collectAsStateWithLifecycle()
    val (activities, names) = state.value
    val me by viewModel.me.collectAsStateWithLifecycle()
    val resources = LocalResources.current
    var thanking by remember { mutableStateOf(false) }
    val others = names.filterKeys { it != me?.userId }
    if (thanking) {
        ThanksDialog(others, { to, emoji, message ->
            viewModel.thank(to, emoji, message)
            thanking = false
        }) { thanking = false }
    }
    RefreshList(state, activities, R.string.feed_empty, viewModel::refreshFeed, { it.id }, header = {
        if (others.isNotEmpty()) {
            OutlinedButton(
                onClick = { thanking = true },
            ) { Text(stringResource(R.string.thanks_title)) }
        }
    }) { activity ->
        Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
            Text(resources.describe(activity, names), style = MaterialTheme.typography.bodyLarge)
            Text(
                DateUtils
                    .getRelativeTimeSpanString(Instant.parse(activity.createdAt).toEpochMilli())
                    .toString(),
                style = MaterialTheme.typography.bodySmall,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            me?.let {
                Reactions(
                    activity,
                    it.userId,
                    it.gold,
                ) { emoji, tip -> viewModel.react(activity.id, emoji, tip) }
            }
        }
    }
}

/** Feed events are structured; the text is built here in the reader's language (also for notifications). */
fun Resources.describe(
    activity: Activity,
    names: Map<String, String>,
): String {
    val actor = activity.actorId?.let { names[it] } ?: getString(R.string.feed_someone)
    val data = activity.data
    val title = data["story_title"]?.jsonPrimitive?.contentOrNull ?: data["title"]?.jsonPrimitive?.contentOrNull ?: ""
    return when (activity.type) {
        "member_joined" -> getString(R.string.feed_joined, actor)
        "member_left" -> getString(R.string.feed_left, actor)
        "quest_created" -> getString(R.string.feed_created, actor, title)
        "quest_completed" -> completed(data, names, actor, title)
        "level_up" -> {
            val level = data["level"]?.jsonPrimitive?.intOrNull ?: 0
            val titleKey = data["title_key"]?.jsonPrimitive?.contentOrNull.orEmpty()
            getString(R.string.feed_level_up, actor, level, getString(titleName(titleKey)))
        }
        else -> partyEvent(activity.type, data, names, actor, title) ?: actor
    }
}

/** Party play (ADR 0013-0014): levels, bosses, curses, swaps, finds and rewards. */
private fun Resources.partyEvent(
    type: String,
    data: JsonObject,
    names: Map<String, String>,
    actor: String,
    title: String,
): String? =
    when (type) {
        "party_level_up" -> {
            val level = data.int("level")
            val titleKey = data["title_key"]?.jsonPrimitive?.contentOrNull.orEmpty()
            getString(R.string.feed_party_level_up, level, getString(partyTitleName(titleKey)))
        }
        "boss_defeated" -> {
            val bosses = data["names"] as? JsonObject
            val boss =
                (bosses?.get(configuration.locales[0].language) ?: bosses?.values?.firstOrNull())
                    ?.jsonPrimitive
                    ?.contentOrNull
                    .orEmpty()
            val reward = data.int("reward")
            if (reward > 0) {
                getString(R.string.feed_boss_defeated, actor, boss, reward)
            } else {
                getString(R.string.feed_boss_defeated_plain, actor, boss)
            }
        }
        "quest_cursed" -> getString(R.string.feed_quest_cursed, title)
        "quest_swapped" -> {
            val other =
                data["with_user_id"]?.jsonPrimitive?.contentOrNull?.let(names::get)
                    ?: getString(R.string.feed_someone)
            val got = data["got"]?.jsonPrimitive?.contentOrNull.orEmpty()
            val gave = data["gave"]?.jsonPrimitive?.contentOrNull.orEmpty()
            getString(R.string.feed_quest_swapped, actor, got, other, gave)
        }
        "item_found" -> getString(R.string.feed_item_found, actor)
        "reward_redeemed" -> getString(R.string.feed_reward_redeemed, actor, title, data.int("cost"))
        else -> adventureEvent(type, data, names, actor)
    }

private fun JsonObject.int(key: String) = this[key]?.jsonPrimitive?.intOrNull ?: 0

private fun Resources.completed(
    data: JsonObject,
    names: Map<String, String>,
    actor: String,
    title: String,
): String {
    val xp = data["xp"]?.jsonPrimitive?.intOrNull ?: 0
    val helpers = (data["helper_ids"] as? JsonArray).orEmpty().mapNotNull { names[it.jsonPrimitive.content] }
    val streak = data["streak"]?.jsonPrimitive?.intOrNull ?: 0
    return buildString {
        append(getString(R.string.feed_completed, actor, title, xp))
        if (helpers.isNotEmpty()) append(' ').append(getString(R.string.feed_helped, helpers.joinToString()))
        if (streak > 1) append(' ').append(getQuantityString(R.plurals.feed_streak, streak, streak))
    }
}

/** The party's adventure book: one short entry per evening. */
@Composable
fun ChronicleTab(viewModel: FeedViewModel = hiltViewModel()) {
    LaunchedEffect(Unit) { viewModel.refreshChronicles() }
    val state by viewModel.chronicles.collectAsStateWithLifecycle()
    RefreshList(state, state.value, R.string.chronicle_empty, viewModel::refreshChronicles, { it.key }) { chronicle ->
        val week = chronicle.kind == "week"
        Card(
            Modifier.fillMaxWidth(),
            colors =
                if (week) {
                    CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer)
                } else {
                    CardDefaults.cardColors()
                },
        ) {
            Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    if (week) {
                        stringResource(
                            R.string.chronicle_week,
                            formatDay(chronicle.day),
                        )
                    } else {
                        formatDay(chronicle.day)
                    },
                    style = MaterialTheme.typography.titleMedium,
                )
                Text(chronicle.text, style = MaterialTheme.typography.bodyLarge)
                ReadAloud(chronicle.text)
            }
        }
    }
}
