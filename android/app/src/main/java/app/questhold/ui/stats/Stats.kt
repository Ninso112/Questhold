// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.stats

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.MonthStats
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

val PERIODS = listOf(3, 6, 12)

data class StatsState(
    val months: Int = PERIODS[1],
    val stats: List<MonthStats> = emptyList(),
    val error: UiError? = null,
)

@HiltViewModel
class StatsViewModel
    @Inject
    constructor(
        private val api: Api,
        party: PartyRepository,
    ) : ViewModel() {
        val party = party.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(StatsState())
        val state = mutableState.asStateFlow()

        fun load(months: Int = state.value.months) {
            mutableState.update { it.copy(months = months) }
            viewModelScope.launch {
                when (val result = outcome { api.monthlyStats(months) }) {
                    is Outcome.Ok -> mutableState.update { it.copy(stats = result.value.months, error = null) }
                    else -> mutableState.update { it.copy(error = result.error()) }
                }
            }
        }
    }

/** XP per member and month, and which kinds of chores the party did (ADR 0018). */
@Composable
fun StatsScreen(
    onBack: () -> Unit,
    viewModel: StatsViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.load() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val party by viewModel.party.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.stats_title), onBack = onBack) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            PERIODS.forEach { m ->
                FilterChip(
                    selected = state.months == m,
                    onClick = { viewModel.load(m) },
                    label = { Text(stringResource(R.string.stats_months, m)) },
                )
            }
        }
        ErrorText(state.error)
        if (state.stats.isEmpty()) return@SubScreen
        val names = party?.members.orEmpty().associate { it.userId to it.displayName }
        val ids =
            state.stats
                .first()
                .members
                .map { it.userId }
        val colors = SERIES.let { palette -> ids.mapIndexed { i, id -> id to palette[i % palette.size] }.toMap() }
        Text(stringResource(R.string.stats_xp), style = MaterialTheme.typography.titleMedium)
        XpChart(state.stats, colors)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            ids.forEach { id ->
                val total = state.stats.sumOf { m -> m.members.firstOrNull { it.userId == id }?.xp ?: 0 }
                val done = state.stats.sumOf { m -> m.members.firstOrNull { it.userId == id }?.questsCompleted ?: 0 }
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Box(Modifier.size(12.dp).background(colors.getValue(id), CircleShape))
                    Text(stringResource(R.string.stats_member, names[id] ?: "?", total, done))
                }
            }
        }
        Text(stringResource(R.string.stats_categories), style = MaterialTheme.typography.titleMedium)
        val totals = categoryTotals(state.stats)
        val most = totals.maxOfOrNull { it.second } ?: 0
        if (totals.isEmpty()) Text(stringResource(R.string.stats_nothing))
        totals.forEach { (category, n) ->
            Text(stringResource(R.string.stats_category, stringResource(categoryName(category)), n))
            LinearProgressIndicator(progress = { n.toFloat() / most }, modifier = Modifier.fillMaxWidth())
        }
    }
}

/** Completed quests per category over all months, most first. */
fun categoryTotals(months: List<MonthStats>): List<Pair<String, Int>> =
    months
        .flatMap { it.categories.entries }
        .groupBy({ it.key }, { it.value })
        .map { (k, v) -> k to v.sum() }
        .sortedByDescending { it.second }

/** One stacked column per month: each member's XP in their colour. */
@Composable
private fun XpChart(
    months: List<MonthStats>,
    colors: Map<String, Color>,
) {
    val top = months.maxOf { m -> m.members.sumOf { it.xp } }.coerceAtLeast(1)
    val summary = months.joinToString { m -> "${m.month}: ${m.members.sumOf { it.xp }} XP" }
    Canvas(Modifier.fillMaxWidth().height(CHART_HEIGHT.dp).semantics { contentDescription = summary }) {
        val slot = size.width / months.size
        val bar = slot * BAR_SHARE
        months.forEachIndexed { i, month ->
            var y = size.height
            month.members.forEach { member ->
                val h = size.height * member.xp / top
                y -= h
                drawRect(colors.getValue(member.userId), Offset(i * slot + (slot - bar) / 2, y), Size(bar, h))
            }
        }
    }
    Row(Modifier.fillMaxWidth()) {
        months.forEach { m ->
            Text(
                m.month.takeLast(2),
                Modifier.weight(1f),
                style = MaterialTheme.typography.labelSmall,
                textAlign = androidx.compose.ui.text.style.TextAlign.Center,
            )
        }
    }
}

private const val CHART_HEIGHT = 160
private const val BAR_SHARE = 0.7f

/** Distinct series colours that read on light and dark backgrounds. */
private val SERIES =
    listOf(
        Color(0xFF4E79A7),
        Color(0xFFF28E2B),
        Color(0xFF59A14F),
        Color(0xFFE15759),
        Color(0xFFB07AA1),
        Color(0xFF76B7B2),
    )

fun categoryName(key: String) =
    when (key) {
        "kitchen" -> R.string.category_kitchen
        "cleaning" -> R.string.category_cleaning
        "laundry" -> R.string.category_laundry
        "garden" -> R.string.category_garden
        "shopping" -> R.string.category_shopping
        "repairs" -> R.string.category_repairs
        "care" -> R.string.category_care
        "paperwork" -> R.string.category_paperwork
        else -> R.string.category_other
    }
