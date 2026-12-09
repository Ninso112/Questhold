// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.GameRepository
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Redemption
import app.questhold.data.Reward
import app.questhold.data.RewardInput
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.ListCard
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
import java.time.Instant
import javax.inject.Inject

const val MAX_REWARD_TITLE = 80
const val MAX_REWARD_COST = 100_000
private const val LEVEL_DIGITS = 3

data class RewardsState(
    val rewards: List<Reward> = emptyList(),
    val redemptions: List<Redemption> = emptyList(),
    val busy: Boolean = false,
    val error: UiError? = null,
    /** The last redemption, to tell the player it worked. */
    val redeemed: String? = null,
)

/** Checks the admin's form; the problem's text, or the input to send. */
fun rewardInput(
    title: String,
    cost: String,
    minLevel: String,
): Pair<Int?, RewardInput?> {
    val price = cost.toIntOrNull()
    val level = minLevel.ifBlank { null }?.toIntOrNull()
    return when {
        title.isBlank() || title.trim().length > MAX_REWARD_TITLE -> R.string.reward_title_invalid to null
        price == null || price !in 1..MAX_REWARD_COST -> R.string.reward_cost_invalid to null
        minLevel.isNotBlank() && (level == null || level < 1) -> R.string.reward_level_invalid to null
        else -> null to RewardInput(title.trim(), null, price, level)
    }
}

@HiltViewModel
class RewardsViewModel
    @Inject
    constructor(
        private val game: GameRepository,
        party: PartyRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(RewardsState())
        val state = mutableState.asStateFlow()

        fun refresh() {
            viewModelScope.launch { reload() }
        }

        private suspend fun reload() {
            (game.rewards() as? Outcome.Ok)?.let { list -> mutableState.update { it.copy(rewards = list.value) } }
            (game.redemptions() as? Outcome.Ok)?.let { list ->
                mutableState.update { it.copy(redemptions = list.value) }
            }
        }

        fun redeem(reward: Reward) =
            run {
                val result = game.redeem(reward.id)
                if (result is Outcome.Ok) mutableState.update { it.copy(redeemed = reward.title) }
                result
            }

        /** A new reward, or changes to [editing]; its description stays. False keeps the form's input. */
        fun save(
            editing: Reward?,
            title: String,
            cost: String,
            minLevel: String,
        ): Boolean {
            val (problem, input) = rewardInput(title, cost, minLevel)
            if (input == null) {
                mutableState.update { it.copy(error = problem?.let(UiError::Res)) }
                return false
            }
            run {
                if (editing == null) {
                    game.createReward(input)
                } else {
                    game.updateReward(editing.id, input.copy(description = editing.description))
                }
            }
            return true
        }

        fun archive(id: String) = run { game.archiveReward(id) }

        fun undo(id: String) = run { game.undoRedemption(id) }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null, redeemed = null) }
            viewModelScope.launch {
                val result = call()
                reload()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

@Composable
fun RewardsScreen(
    onBack: () -> Unit,
    viewModel: RewardsViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val me by viewModel.me.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    var confirm by remember { mutableStateOf<Reward?>(null) }
    var editing by remember { mutableStateOf<Reward?>(null) }
    SubScreen(title = stringResource(R.string.rewards_title), onBack = onBack) {
        val current = me ?: return@SubScreen
        val admin = current.partyRole == "admin"
        Text(stringResource(R.string.gold_amount, current.gold), style = MaterialTheme.typography.titleLarge)
        Text(stringResource(R.string.rewards_hint), style = MaterialTheme.typography.bodySmall)
        ErrorText(state.error)
        state.redeemed?.let {
            Text(
                stringResource(R.string.rewards_redeemed, it),
                color = MaterialTheme.colorScheme.primary,
            )
        }
        if (state.rewards.isEmpty()) {
            Text(
                stringResource(if (admin) R.string.rewards_empty_admin else R.string.rewards_empty),
            )
        }
        state.rewards.forEach { reward ->
            ListCard {
                Text(reward.title, style = MaterialTheme.typography.titleMedium)
                reward.description?.let { Text(it) }
                Text(
                    reward.minLevel?.let { stringResource(R.string.reward_cost_level, reward.cost, it) }
                        ?: stringResource(R.string.reward_cost, reward.cost),
                    style = MaterialTheme.typography.bodySmall,
                )
                Row(
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    OutlinedButton(
                        onClick = { confirm = reward },
                        enabled =
                            !state.busy && current.gold >= reward.cost && current.level >= (reward.minLevel ?: 0),
                    ) { Text(stringResource(R.string.rewards_redeem)) }
                    if (admin) {
                        TextButton(onClick = { editing = reward }, enabled = !state.busy) {
                            Text(stringResource(R.string.action_edit))
                        }
                        TextButton(onClick = { viewModel.archive(reward.id) }, enabled = !state.busy) {
                            Text(stringResource(R.string.rewards_archive))
                        }
                    }
                }
            }
        }
        if (admin) {
            RewardForm(editing, state.busy, { editing = null }) { title, cost, level ->
                viewModel.save(editing, title, cost, level).also { if (it) editing = null }
            }
        }
        if (state.redemptions.isNotEmpty()) {
            Text(stringResource(R.string.rewards_history), style = MaterialTheme.typography.titleMedium)
            state.redemptions.forEach { redemption ->
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        stringResource(
                            R.string.rewards_history_row,
                            redemption.title,
                            redemption.cost,
                            DateUtils
                                .getRelativeTimeSpanString(
                                    Instant.parse(redemption.createdAt).toEpochMilli(),
                                ).toString(),
                        ),
                        modifier = Modifier.weight(1f),
                    )
                    if (admin) {
                        TextButton(onClick = { viewModel.undo(redemption.id) }, enabled = !state.busy) {
                            Text(stringResource(R.string.rewards_undo))
                        }
                    }
                }
            }
        }
    }
    confirm?.let { reward ->
        AlertDialog(
            onDismissRequest = { confirm = null },
            title = { Text(reward.title) },
            text = { Text(stringResource(R.string.rewards_confirm, reward.cost)) },
            confirmButton = {
                TextButton(onClick = {
                    confirm = null
                    viewModel.redeem(reward)
                }) { Text(stringResource(R.string.rewards_redeem)) }
            },
            dismissButton = {
                TextButton(
                    onClick = { confirm = null },
                ) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
}

/** Creates a reward, or edits [editing] when one is chosen. */
@Composable
private fun RewardForm(
    editing: Reward?,
    busy: Boolean,
    onCancel: () -> Unit,
    onSave: (String, String, String) -> Boolean,
) {
    var title by remember(editing) { mutableStateOf(editing?.title.orEmpty()) }
    var cost by remember(editing) { mutableStateOf(editing?.cost?.toString().orEmpty()) }
    var minLevel by remember(editing) { mutableStateOf(editing?.minLevel?.toString().orEmpty()) }
    Text(
        editing?.let { stringResource(R.string.rewards_edit, it.title) } ?: stringResource(R.string.rewards_new),
        style = MaterialTheme.typography.titleMedium,
    )
    OutlinedTextField(
        value = title,
        onValueChange = { title = it.take(MAX_REWARD_TITLE) },
        label = { Text(stringResource(R.string.reward_title)) },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = cost,
            onValueChange = { cost = it.filter(Char::isDigit).take(MAX_REWARD_COST.toString().length) },
            label = { Text(stringResource(R.string.reward_cost_label)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        OutlinedTextField(
            value = minLevel,
            onValueChange = { minLevel = it.filter(Char::isDigit).take(LEVEL_DIGITS) },
            label = { Text(stringResource(R.string.reward_min_level)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
    }
    BusyButton(stringResource(if (editing == null) R.string.rewards_create else R.string.action_save), busy) {
        if (onSave(title, cost, minLevel)) {
            title = ""
            cost = ""
            minLevel = ""
        }
    }
    if (editing != null) TextButton(onClick = onCancel) { Text(stringResource(R.string.action_cancel)) }
}
