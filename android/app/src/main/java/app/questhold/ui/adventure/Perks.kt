// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.adventure

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Consumable
import app.questhold.data.Me
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Prize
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

data class PerksState(
    val consumables: List<Consumable> = emptyList(),
    val prize: Prize? = null,
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class PerksViewModel
    @Inject
    constructor(
        private val api: Api,
        private val party: PartyRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(PerksState())
        val state = mutableState.asStateFlow()

        fun refresh() {
            viewModelScope.launch {
                party.refreshMe()
                (outcome { api.items().consumables } as? Outcome.Ok)?.let { found ->
                    mutableState.update { it.copy(consumables = found.value) }
                }
            }
        }

        fun raise(key: String) = run { party.storeMe { api.raiseTalent(key) } }

        fun reset() = run { party.storeMe { api.resetTalents() } }

        fun buy(key: String) = run { party.storeMe { api.buyConsumable(key) } }

        fun use(key: String) = run { party.storeMe { api.useConsumable(key) } }

        fun spin() =
            run {
                val result = outcome { api.spinWheel() }
                if (result is Outcome.Ok) {
                    party.storeMe { result.value.me }
                    mutableState.update { it.copy(prize = result.value.prize) }
                }
                result
            }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null, prize = null) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** Talents, consumables and the wheel of fortune (ADR 0017). */
@Composable
fun PerksScreen(
    onBack: () -> Unit,
    viewModel: PerksViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val me by viewModel.me.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.perks_title), onBack = onBack) {
        val current = me ?: return@SubScreen
        Text(stringResource(R.string.gold_amount, current.gold), style = MaterialTheme.typography.titleLarge)
        ErrorText(state.error)
        Wheel(current, state, viewModel::spin)
        Talents(current, state.busy, viewModel)
        Consumables(current, state, viewModel)
    }
}

@Composable
private fun Wheel(
    me: Me,
    state: PerksState,
    spin: () -> Unit,
) {
    Text(stringResource(R.string.wheel_title), style = MaterialTheme.typography.titleMedium)
    Text(stringResource(R.string.wheel_hint), style = MaterialTheme.typography.bodySmall)
    Button(onClick = spin, enabled = me.wheelReady && !state.busy) { Text(stringResource(R.string.wheel_spin)) }
    state.prize?.let { prize ->
        Text(
            when (prize.kind) {
                "gold" -> stringResource(R.string.wheel_won_gold, prize.amount)
                "shield" -> stringResource(R.string.wheel_won_shield)
                "consumable" ->
                    stringResource(
                        R.string.wheel_won_consumable,
                        consumableName(prize.key, state.consumables),
                    )
                else -> stringResource(R.string.wheel_won_item)
            },
            style = MaterialTheme.typography.titleMedium,
            color = MaterialTheme.colorScheme.primary,
        )
    }
}

private fun consumableName(
    key: String?,
    catalog: List<Consumable>,
) = catalog.firstOrNull { it.key == key }?.let { "${it.emoji} ${it.name}" } ?: key.orEmpty()

@Composable
private fun Talents(
    me: Me,
    busy: Boolean,
    viewModel: PerksViewModel,
) {
    Text(stringResource(R.string.talents_title), style = MaterialTheme.typography.titleMedium)
    Text(stringResource(R.string.talents_points, me.talentPoints), style = MaterialTheme.typography.bodySmall)
    me.talents.forEach { talent ->
        Card(Modifier.fillMaxWidth()) {
            Row(
                Modifier.padding(12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(
                        stringResource(
                            R.string.talent_rank,
                            stringResource(talentName(talent.key)),
                            talent.rank,
                            talent.max,
                        ),
                        style = MaterialTheme.typography.titleSmall,
                    )
                    Text(stringResource(talentEffect(talent.key)), style = MaterialTheme.typography.bodySmall)
                }
                OutlinedButton(
                    onClick = { viewModel.raise(talent.key) },
                    enabled = !busy && me.talentPoints > 0 && talent.rank < talent.max,
                ) { Text("+1") }
            }
        }
    }
    if (me.talents.any { it.rank > 0 }) {
        TextButton(onClick = viewModel::reset, enabled = !busy && me.gold >= TALENT_RESET_PRICE) {
            Text(stringResource(R.string.talents_reset, TALENT_RESET_PRICE))
        }
    }
}

const val TALENT_RESET_PRICE = 200

fun talentName(key: String) =
    when (key) {
        "diligence" -> R.string.talent_diligence
        "fortune" -> R.string.talent_fortune
        "luck" -> R.string.talent_luck
        else -> R.string.talent_thrift
    }

private fun talentEffect(key: String) =
    when (key) {
        "diligence" -> R.string.talent_diligence_effect
        "fortune" -> R.string.talent_fortune_effect
        "luck" -> R.string.talent_luck_effect
        else -> R.string.talent_thrift_effect
    }

@Composable
private fun Consumables(
    me: Me,
    state: PerksState,
    viewModel: PerksViewModel,
) {
    Text(stringResource(R.string.consumables_title), style = MaterialTheme.typography.titleMedium)
    Text(stringResource(R.string.consumables_hint), style = MaterialTheme.typography.bodySmall)
    state.consumables.forEach { item ->
        val owned = me.consumables.firstOrNull { it.key == item.key }
        Card(Modifier.fillMaxWidth()) {
            Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(item.emoji, style = MaterialTheme.typography.headlineMedium)
                    Column(Modifier.weight(1f)) {
                        Text(item.name, style = MaterialTheme.typography.titleSmall)
                        Text(item.description, style = MaterialTheme.typography.bodySmall)
                        Text(
                            if (owned?.active == true) {
                                stringResource(R.string.consumable_active, owned.count)
                            } else {
                                stringResource(R.string.consumable_owned, owned?.count ?: 0)
                            },
                            style = MaterialTheme.typography.labelMedium,
                        )
                    }
                }
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedButton(onClick = { viewModel.buy(item.key) }, enabled = !state.busy) {
                        Text(stringResource(R.string.shop_buy, item.price))
                    }
                    OutlinedButton(
                        onClick = { viewModel.use(item.key) },
                        enabled = !state.busy && (owned?.count ?: 0) > 0 && owned?.active != true,
                    ) { Text(stringResource(R.string.consumable_use)) }
                }
            }
        }
    }
}
