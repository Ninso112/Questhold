// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.GameRepository
import app.questhold.data.Item
import app.questhold.data.Me
import app.questhold.data.Meta
import app.questhold.data.Outcome
import app.questhold.data.OwnedItem
import app.questhold.data.PartyRepository
import app.questhold.ui.ErrorText
import app.questhold.ui.PET_EMOJI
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

const val MAX_PET_NAME = 30
const val MAX_SHOWN_ITEMS = 3

data class ShopState(
    val catalog: List<Item> = emptyList(),
    val owned: List<OwnedItem> = emptyList(),
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class ShopViewModel
    @Inject
    constructor(
        private val game: GameRepository,
        private val party: PartyRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val meta = party.meta.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(ShopState())
        val state = mutableState.asStateFlow()

        fun refresh() {
            viewModelScope.launch {
                party.refreshMeta()
                (game.items() as? Outcome.Ok)?.let { items -> mutableState.update { it.copy(catalog = items.value) } }
                loadOwned()
            }
        }

        private suspend fun loadOwned() {
            val id = me.value?.userId ?: (party.refreshMe() as? Outcome.Ok)?.value?.userId ?: return
            (game.profile(id) as? Outcome.Ok)?.let { profile ->
                mutableState.update { it.copy(owned = profile.value.items) }
            }
        }

        fun buy(key: String) =
            run {
                val result = game.buyItem(key)
                loadOwned()
                result
            }

        fun show(
            key: String,
            displayed: Boolean,
        ) = run {
            val result = game.showItem(key, displayed)
            loadOwned()
            result
        }

        fun adopt(
            species: String,
            name: String,
        ) {
            if (name.isBlank() || name.trim().length > MAX_PET_NAME) {
                mutableState.update { it.copy(error = UiError.Res(R.string.pet_name_invalid)) }
                return
            }
            run { game.adoptPet(species, name) }
        }

        fun feed() = run { game.feedPet() }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** Gold to spend: shop items, the showcase of found and bought items, and the pet. */
@Composable
fun ShopScreen(
    onBack: () -> Unit,
    viewModel: ShopViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val me by viewModel.me.collectAsStateWithLifecycle()
    val meta by viewModel.meta.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.shop_title), onBack = onBack) {
        val current = me ?: return@SubScreen
        Text(stringResource(R.string.gold_amount, current.gold), style = MaterialTheme.typography.titleLarge)
        ErrorText(state.error)
        meta?.let { PetSection(current, it, state.busy, viewModel) }
        val owned = state.owned.associateBy { it.key }
        Text(stringResource(R.string.shop_for_sale), style = MaterialTheme.typography.titleMedium)
        state.catalog.filter { it.price != null }.forEach { item ->
            ItemCard(item) {
                if (item.key in owned) {
                    Text(stringResource(R.string.shop_owned))
                } else {
                    OutlinedButton(
                        onClick = { viewModel.buy(item.key) },
                        enabled = !state.busy && current.gold >= (item.price ?: 0),
                    ) { Text(stringResource(R.string.shop_buy, item.price ?: 0)) }
                }
            }
        }
        Text(stringResource(R.string.shop_collection), style = MaterialTheme.typography.titleMedium)
        Text(stringResource(R.string.shop_collection_hint, MAX_SHOWN_ITEMS), style = MaterialTheme.typography.bodySmall)
        val shown = state.owned.count { it.displayed }
        state.catalog.filter { it.key in owned }.forEach { item ->
            val displayed = owned[item.key]?.displayed == true
            ItemCard(item) {
                Switch(
                    checked = displayed,
                    onCheckedChange = { viewModel.show(item.key, it) },
                    enabled = !state.busy && (displayed || shown < MAX_SHOWN_ITEMS),
                )
            }
        }
        val missing = state.catalog.count { it.price == null && it.key !in owned }
        if (missing > 0) Text(stringResource(R.string.shop_undiscovered, missing))
    }
}

@Composable
private fun ItemCard(
    item: Item,
    action: @Composable () -> Unit,
) {
    Card(Modifier.fillMaxWidth()) {
        Row(
            Modifier.padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(item.emoji, style = MaterialTheme.typography.headlineMedium)
            Column(Modifier.weight(1f)) {
                Text(item.name, style = MaterialTheme.typography.titleMedium)
                Text(stringResource(rarityName(item.rarity)), style = MaterialTheme.typography.labelMedium)
                Text(item.description, style = MaterialTheme.typography.bodySmall)
            }
            action()
        }
    }
}

private fun rarityName(rarity: String): Int =
    when (rarity) {
        "rare" -> R.string.rarity_rare
        "epic" -> R.string.rarity_epic
        "legendary" -> R.string.rarity_legendary
        else -> R.string.rarity_common
    }

@Composable
private fun PetSection(
    me: Me,
    meta: Meta,
    busy: Boolean,
    viewModel: ShopViewModel,
) {
    val pet = me.pet
    Text(stringResource(R.string.pet_title), style = MaterialTheme.typography.titleMedium)
    pet?.let { PetCard(it) }
    var species by remember(pet) { mutableStateOf(pet?.species ?: meta.petSpecies.firstOrNull().orEmpty()) }
    var name by remember(pet) { mutableStateOf(pet?.name.orEmpty()) }
    // The species is fixed once adopted.
    if (pet == null) {
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            meta.petSpecies.forEach { key ->
                FilterChip(
                    selected = species == key,
                    onClick = { species = key },
                    label = { Text(PET_EMOJI[key] ?: key) },
                )
            }
        }
    }
    OutlinedTextField(
        value = name,
        onValueChange = { name = it.take(MAX_PET_NAME) },
        label = { Text(stringResource(R.string.pet_name)) },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (pet == null || name != pet.name) {
            OutlinedButton(onClick = { viewModel.adopt(species, name) }, enabled = !busy) {
                Text(stringResource(if (pet == null) R.string.pet_adopt else R.string.action_save))
            }
        }
        if (pet != null) {
            OutlinedButton(onClick = viewModel::feed, enabled = !busy && me.gold >= meta.prices.petFood) {
                Text(stringResource(R.string.pet_feed, meta.prices.petFood))
            }
        }
    }
    Text(stringResource(R.string.pet_hint), style = MaterialTheme.typography.bodySmall)
}
