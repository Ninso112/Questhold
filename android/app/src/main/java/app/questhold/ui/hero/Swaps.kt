// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.GameRepository
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestRepository
import app.questhold.data.SwapOffer
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

/** Whose an open quest is for swapping: the assignee, or whoever claimed a quest for everyone. */
fun Quest.owner(): String? = assigneeId ?: acceptedBy

data class SwapsState(
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class SwapsViewModel
    @Inject
    constructor(
        private val game: GameRepository,
        private val party: PartyRepository,
        private val quests: QuestRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val members =
            party.party.map { it?.members.orEmpty() }.stateIn(
                viewModelScope,
                SharingStarted.Eagerly,
                emptyList(),
            )
        val swaps = party.swaps.map { it.orEmpty() }.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
        val open =
            quests.open
                .map { list -> list.filter { !it.pendingSync }.map { it.quest } }
                .stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
        private val mutableState = MutableStateFlow(SwapsState())
        val state = mutableState.asStateFlow()

        fun refresh() {
            viewModelScope.launch {
                party.refreshSwaps()
                quests.refresh()
            }
        }

        fun offer(offer: SwapOffer) = run { game.offerSwap(offer) }

        fun decide(
            id: String,
            decision: String,
        ) = run {
            val result = game.decideSwap(id, decision)
            if (decision == "accept") quests.refresh()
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

@Composable
fun SwapsScreen(
    onBack: () -> Unit,
    viewModel: SwapsViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val me by viewModel.me.collectAsStateWithLifecycle()
    val members by viewModel.members.collectAsStateWithLifecycle()
    val swaps by viewModel.swaps.collectAsStateWithLifecycle()
    val open by viewModel.open.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    val names = members.associate { it.userId to it.displayName }
    SubScreen(title = stringResource(R.string.swaps_title), onBack = onBack) {
        val myId = me?.userId ?: return@SubScreen
        Text(stringResource(R.string.swaps_hint), style = MaterialTheme.typography.bodySmall)
        ErrorText(state.error)
        if (swaps.isEmpty()) Text(stringResource(R.string.swaps_empty))
        swaps.forEach { swap ->
            val incoming = swap.toUserId == myId
            Card(Modifier.fillMaxWidth()) {
                Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Text(
                        if (incoming) {
                            stringResource(
                                R.string.swaps_incoming,
                                names[swap.fromUserId] ?: "?",
                                swap.give.title,
                                swap.take.title,
                            )
                        } else {
                            stringResource(
                                R.string.swaps_outgoing,
                                names[swap.toUserId] ?: "?",
                                swap.give.title,
                                swap.take.title,
                            )
                        },
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                        if (incoming) {
                            OutlinedButton(onClick = { viewModel.decide(swap.id, "accept") }, enabled = !state.busy) {
                                Text(stringResource(R.string.swaps_accept))
                            }
                            TextButton(onClick = { viewModel.decide(swap.id, "decline") }, enabled = !state.busy) {
                                Text(stringResource(R.string.swaps_decline))
                            }
                        } else {
                            TextButton(onClick = { viewModel.decide(swap.id, "withdraw") }, enabled = !state.busy) {
                                Text(stringResource(R.string.swaps_withdraw))
                            }
                        }
                    }
                }
            }
        }
        NewSwap(myId, open, names, state.busy, viewModel::offer)
    }
}

@Composable
private fun NewSwap(
    myId: String,
    open: List<Quest>,
    names: Map<String, String>,
    busy: Boolean,
    onOffer: (SwapOffer) -> Unit,
) {
    val mine = open.filter { it.owner() == myId }
    val theirs = open.filter { it.owner() != null && it.owner() != myId }
    var give by remember { mutableStateOf<Quest?>(null) }
    var take by remember { mutableStateOf<Quest?>(null) }
    Text(stringResource(R.string.swaps_new), style = MaterialTheme.typography.titleMedium)
    if (mine.isEmpty() || theirs.isEmpty()) {
        Text(stringResource(R.string.swaps_none_possible))
        return
    }
    QuestPicker(stringResource(R.string.swaps_give), give, mine) { give = it }
    QuestPicker(stringResource(R.string.swaps_take), take, theirs, names) { take = it }
    val offer =
        give?.let { g ->
            take?.owner()?.let { owner -> SwapOffer(owner, g.id, take!!.id) }
        }
    BusyButton(stringResource(R.string.swaps_offer), busy) {
        offer?.let {
            onOffer(it)
            give = null
            take = null
        }
    }
}

@Composable
private fun QuestPicker(
    label: String,
    selected: Quest?,
    quests: List<Quest>,
    names: Map<String, String> = emptyMap(),
    onPick: (Quest) -> Unit,
) {
    var expanded by remember { mutableStateOf(false) }
    val describe = { quest: Quest ->
        quest.owner()?.let(names::get)?.let { "${quest.displayTitle} ($it)" } ?: quest.displayTitle
    }
    Text(label, style = MaterialTheme.typography.titleSmall)
    Box {
        OutlinedButton(onClick = { expanded = true }) {
            Text(selected?.let(describe) ?: stringResource(R.string.swaps_pick))
        }
        DropdownMenu(expanded = expanded, onDismissRequest = { expanded = false }) {
            quests.forEach { quest ->
                DropdownMenuItem(text = { Text(describe(quest)) }, onClick = {
                    onPick(quest)
                    expanded = false
                })
            }
        }
    }
}
