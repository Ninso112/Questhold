// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.adventure

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Adventure
import app.questhold.data.Api
import app.questhold.data.Building
import app.questhold.data.Chapter
import app.questhold.data.Donation
import app.questhold.data.Duel
import app.questhold.data.DuelChallenge
import app.questhold.data.Features
import app.questhold.data.GuildOrder
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.ListCard
import app.questhold.ui.LocalFeatures
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.ui.formatDay
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

const val MAX_STAKE = 500
private const val STAKE_DIGITS = 3
val DUEL_DAYS = listOf(1, 3, 7)

data class AdventureState(
    /** Without the adventure only the duels are shown. */
    val adventure: Adventure? = null,
    val duels: List<Duel> = emptyList(),
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class AdventureViewModel
    @Inject
    constructor(
        private val api: Api,
        private val party: PartyRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val members = party.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(AdventureState())
        val state = mutableState.asStateFlow()

        fun refresh() = run { load() }

        private suspend fun load(): Outcome<*> {
            val features = party.party.first()?.features ?: Features()
            if (!features.adventure) {
                val result = outcome { if (features.duels) api.duels().items else emptyList() }
                if (result is Outcome.Ok) mutableState.update { it.copy(adventure = null, duels = result.value) }
                return result
            }
            val result = outcome { api.adventure() }
            if (result is Outcome.Ok) {
                mutableState.update {
                    it.copy(
                        adventure = result.value,
                        duels = result.value.duels,
                    )
                }
            }
            return result
        }

        fun donate(
            key: String,
            amount: Int,
        ) = run {
            val result = outcome { api.donate(key, Donation(amount)) }
            if (result is Outcome.Ok) {
                mutableState.update { it.copy(adventure = result.value, duels = result.value.duels) }
                party.refreshMe()
            }
            result
        }

        fun challenge(
            opponent: String,
            stake: Int,
            days: Int,
        ) = duel { api.challenge(DuelChallenge(opponent, stake, days)) }

        fun accept(id: String) = duel { api.acceptDuel(id) }

        fun decline(id: String) = duel { api.declineDuel(id) }

        fun withdraw(id: String) = duel { api.withdrawDuel(id) }

        private fun duel(call: suspend () -> Any) =
            run {
                val result = outcome { call() }
                if (result is Outcome.Ok) {
                    party.refreshMe()
                    load()
                }
                result
            }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** The party's shared goals: season, campaign, guild orders, buildings, the current event and duels. */
@Composable
fun AdventureScreen(
    onBack: () -> Unit,
    viewModel: AdventureViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val me by viewModel.me.collectAsStateWithLifecycle()
    val party by viewModel.members.collectAsStateWithLifecycle()
    val features = LocalFeatures.current
    val title = if (features.adventure) R.string.adventure_title else R.string.duels_title
    SubScreen(title = stringResource(title), onBack = onBack) {
        ErrorText(state.error)
        val names = party?.members.orEmpty().associate { it.userId to it.displayName }
        val duels = @Composable {
            if (features.duels) Duels(state.duels, me?.userId.orEmpty(), names, me?.gold ?: 0, state.busy, viewModel)
        }
        val adventure = state.adventure
        if (adventure == null) {
            duels()
            return@SubScreen
        }
        adventure.event?.let { event ->
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer)) {
                Column(Modifier.padding(16.dp).fillMaxWidth()) {
                    Text(stringResource(eventName(event.kind)), style = MaterialTheme.typography.titleMedium)
                    Text(stringResource(eventEffect(event.kind)))
                }
            }
        }
        Season(adventure)
        adventure.campaign.firstOrNull { it.completedAt == null }?.let { Campaign(it, adventure.campaign) }
        Orders(adventure.orders)
        Buildings(adventure.buildings, me?.gold ?: 0, state.busy, viewModel)
        duels()
    }
}

@Composable
private fun Goal(
    label: String,
    progress: Int,
    goal: Int,
) {
    Text(label, style = MaterialTheme.typography.bodyMedium)
    LinearProgressIndicator(
        progress = { progress.toFloat() / goal.coerceAtLeast(1) },
        modifier = Modifier.fillMaxWidth(),
    )
}

@Composable
private fun Season(adventure: Adventure) {
    val season = adventure.season
    Text(
        stringResource(R.string.season_title, stringResource(seasonName(season.name)), formatDay(season.ends)),
        style = MaterialTheme.typography.titleMedium,
    )
    season.tiers.forEach { tier ->
        val name = stringResource(tierName(tier.tier))
        Goal(
            if (tier.reached) {
                stringResource(R.string.season_tier_reached, name, tier.reward)
            } else {
                stringResource(R.string.season_tier, name, minOf(season.xp, tier.xp), tier.xp, tier.reward)
            },
            season.xp,
            tier.xp,
        )
    }
}

@Composable
private fun Campaign(
    current: Chapter,
    all: List<Chapter>,
) {
    var showEarlier by remember { mutableStateOf(false) }
    Text(
        stringResource(R.string.campaign_chapter, current.chapter, current.title),
        style = MaterialTheme.typography.titleMedium,
    )
    Text(if (current.textsPending) stringResource(R.string.campaign_writing) else current.text)
    Goal(stringResource(R.string.campaign_progress, current.progress, current.goal), current.progress, current.goal)
    val earlier = all.filter { it.completedAt != null }
    if (earlier.isNotEmpty()) {
        TextButton(
            onClick = { showEarlier = !showEarlier },
        ) { Text(stringResource(R.string.campaign_earlier, earlier.size)) }
        if (showEarlier) {
            earlier.forEach {
                Text(
                    stringResource(R.string.campaign_chapter, it.chapter, it.title),
                    style = MaterialTheme.typography.titleSmall,
                )
                Text(it.text, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

@Composable
private fun Orders(orders: List<GuildOrder>) {
    Text(stringResource(R.string.orders_title), style = MaterialTheme.typography.titleMedium)
    orders.forEach { order ->
        val text = stringResource(orderText(order.key), order.target)
        Goal(
            if (order.doneAt != null) {
                stringResource(R.string.order_done, text, order.reward)
            } else {
                stringResource(
                    R.string.order_open,
                    text,
                    minOf(order.progress, order.target),
                    order.target,
                    order.reward,
                )
            },
            order.progress,
            order.target,
        )
    }
}

@Composable
private fun Buildings(
    buildings: List<Building>,
    gold: Int,
    busy: Boolean,
    viewModel: AdventureViewModel,
) {
    Text(stringResource(R.string.buildings_title), style = MaterialTheme.typography.titleMedium)
    Text(stringResource(R.string.buildings_hint), style = MaterialTheme.typography.bodySmall)
    buildings.forEach { building ->
        ListCard {
            Text(
                stringResource(
                    R.string.building_level,
                    stringResource(buildingName(building.key)),
                    building.level,
                    building.maxLevel,
                ),
                style = MaterialTheme.typography.titleSmall,
            )
            Text(stringResource(buildingEffect(building.key)), style = MaterialTheme.typography.bodySmall)
            val cost = building.nextCost ?: return@ListCard
            Goal(stringResource(R.string.building_funds, building.funds, cost), building.funds, cost)
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                DONATIONS.forEach { amount ->
                    OutlinedButton(
                        onClick = { viewModel.donate(building.key, amount) },
                        enabled = !busy && gold >= amount,
                    ) { Text(stringResource(R.string.gold_short, amount)) }
                }
            }
        }
    }
}

private val DONATIONS = listOf(10, 50, 100)

@Composable
private fun Duels(
    duels: List<Duel>,
    myId: String,
    names: Map<String, String>,
    gold: Int,
    busy: Boolean,
    viewModel: AdventureViewModel,
) {
    Text(stringResource(R.string.duels_title), style = MaterialTheme.typography.titleMedium)
    val name = { id: String -> names[id] ?: "?" }
    duels.forEach { duel ->
        ListCard {
            Text(
                stringResource(R.string.duel_line, name(duel.challengerId), name(duel.opponentId), duel.stake),
                style = MaterialTheme.typography.titleSmall,
            )
            Text(duelStatus(duel, name))
            DuelActions(duel, myId, busy, viewModel)
        }
    }
    val others = names.keys.filter { it != myId }
    if (others.isNotEmpty()) Challenge(others, name, gold, busy, viewModel)
}

@Composable
private fun duelStatus(
    duel: Duel,
    name: (String) -> String,
) = when {
    duel.status == "open" ->
        stringResource(
            R.string.duel_open,
            pluralStringResource(R.plurals.duel_days, duel.days, duel.days),
        )
    duel.winnerId != null -> stringResource(R.string.duel_won, name(duel.winnerId))
    duel.status == "ended" -> stringResource(R.string.duel_draw)
    else ->
        stringResource(
            R.string.duel_running,
            duel.challengerXp,
            duel.opponentXp,
            formatDay(duel.endsAt.orEmpty().take(DATE_LENGTH)),
        )
}

private const val DATE_LENGTH = 10

@Composable
private fun DuelActions(
    duel: Duel,
    myId: String,
    busy: Boolean,
    viewModel: AdventureViewModel,
) {
    if (duel.status != "open") return
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (duel.opponentId == myId) {
            OutlinedButton(
                onClick = { viewModel.accept(duel.id) },
                enabled = !busy,
            ) { Text(stringResource(R.string.duel_accept)) }
            TextButton(
                onClick = { viewModel.decline(duel.id) },
                enabled = !busy,
            ) { Text(stringResource(R.string.duel_decline)) }
        } else if (duel.challengerId == myId) {
            TextButton(
                onClick = { viewModel.withdraw(duel.id) },
                enabled = !busy,
            ) { Text(stringResource(R.string.duel_withdraw)) }
        }
    }
}

@Composable
private fun Challenge(
    others: List<String>,
    name: (String) -> String,
    gold: Int,
    busy: Boolean,
    viewModel: AdventureViewModel,
) {
    var opponent by remember { mutableStateOf(others.first()) }
    var stake by remember { mutableStateOf("0") }
    var days by remember { mutableIntStateOf(DUEL_DAYS[1]) }
    Text(stringResource(R.string.duel_challenge_hint), style = MaterialTheme.typography.bodySmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        others.forEach { id ->
            FilterChip(selected = opponent == id, onClick = { opponent = id }, label = { Text(name(id)) })
        }
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        DUEL_DAYS.forEach { d ->
            FilterChip(
                selected = days == d,
                onClick = { days = d },
                label = { Text(pluralStringResource(R.plurals.duel_days, d, d)) },
            )
        }
    }
    val amount = stake.toIntOrNull()
    val valid = amount != null && amount in 0..minOf(MAX_STAKE, gold)
    OutlinedTextField(
        value = stake,
        onValueChange = { stake = it.filter(Char::isDigit).take(STAKE_DIGITS) },
        label = { Text(stringResource(R.string.duel_stake, MAX_STAKE)) },
        isError = !valid,
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        singleLine = true,
    )
    OutlinedButton(onClick = { viewModel.challenge(opponent, amount ?: 0, days) }, enabled = !busy && valid) {
        Text(stringResource(R.string.duel_challenge))
    }
}
