// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.home

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyListScope
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.HorizontalDivider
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
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Features
import app.questhold.data.MaintenanceTask
import app.questhold.data.Room
import app.questhold.data.RoomInput
import app.questhold.data.ShoppingCheck
import app.questhold.data.ShoppingInput
import app.questhold.data.ShoppingItem
import app.questhold.data.Template
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.LocalFeatures
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.ui.quests.Prefill
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

const val MAX_ITEM_NAME = 80
const val MAX_ROOM_NAME = 40

data class HouseholdState(
    val shopping: List<ShoppingItem> = emptyList(),
    val rooms: List<Room> = emptyList(),
    val templates: List<Template> = emptyList(),
    val maintenance: List<MaintenanceTask> = emptyList(),
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class HouseholdViewModel
    @Inject
    constructor(
        private val api: Api,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(HouseholdState())
        val state = mutableState.asStateFlow()

        /** Loads what the party has: no shopping list or rooms where they are off. */
        fun refresh(features: Features) =
            act {
                val shopping = if (features.shopping) api.shopping().items else emptyList()
                val rooms = if (features.rooms) api.rooms().items else emptyList()
                val templates = api.templates().items
                val maintenance = api.maintenance().items
                mutableState.update {
                    it.copy(
                        shopping = shopping,
                        rooms = rooms,
                        templates = templates,
                        maintenance = maintenance,
                    )
                }
            }

        fun addItem(name: String) =
            act {
                val item = api.addShopping(ShoppingInput(name.trim()))
                mutableState.update { it.copy(shopping = it.shopping + item) }
            }

        fun check(
            item: ShoppingItem,
            checked: Boolean,
        ) = act {
            val updated = api.checkShopping(item.id, ShoppingCheck(checked))
            mutableState.update { state ->
                state.copy(
                    shopping =
                        state.shopping.map {
                            if (it.id ==
                                item.id
                            ) {
                                updated
                            } else {
                                it
                            }
                        },
                )
            }
        }

        fun clearChecked() =
            act {
                api.clearShopping()
                mutableState.update { state -> state.copy(shopping = state.shopping.filter { it.checkedAt == null }) }
            }

        fun addRoom(
            name: String,
            emoji: String,
        ) = act {
            val room = api.createRoom(RoomInput(name.trim(), emoji.trim().ifEmpty { DEFAULT_ROOM_EMOJI }))
            mutableState.update { it.copy(rooms = it.rooms + room) }
        }

        fun renameRoom(
            id: String,
            name: String,
            emoji: String,
        ) = act {
            val room = api.renameRoom(id, RoomInput(name.trim(), emoji.trim().ifEmpty { DEFAULT_ROOM_EMOJI }))
            mutableState.update { state -> state.copy(rooms = state.rooms.map { if (it.id == id) room else it }) }
        }

        fun deleteRoom(id: String) =
            act {
                api.deleteRoom(id)
                mutableState.update { state -> state.copy(rooms = state.rooms.filter { it.id != id }) }
            }

        fun deleteTemplate(id: String) =
            act {
                api.deleteTemplate(id)
                mutableState.update { state -> state.copy(templates = state.templates.filter { it.id != id }) }
            }

        private fun act(block: suspend () -> Unit) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = outcome { block() }
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

private const val DEFAULT_ROOM_EMOJI = "🏠"

/** Shopping list, rooms, templates and the maintenance catalogue (ADR 0016). */
@Composable
fun HouseholdTab(
    newQuest: (Prefill) -> Unit,
    viewModel: HouseholdViewModel = hiltViewModel(),
) {
    val features = LocalFeatures.current
    LaunchedEffect(features) { viewModel.refresh(features) }
    val state by viewModel.state.collectAsStateWithLifecycle()
    // Lazy: the shopping list alone may hold 200 items.
    LazyColumn(
        Modifier
            .fillMaxSize()
            .widthIn(max = 688.dp),
        contentPadding = PaddingValues(24.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        item { ErrorText(state.error) }
        if (features.shopping) {
            shopping(state, viewModel)
            item { HorizontalDivider() }
        }
        if (features.rooms) {
            rooms(state, viewModel)
            item { HorizontalDivider() }
        }
        item { Text(stringResource(R.string.templates_title), style = MaterialTheme.typography.titleMedium) }
        if (state.templates.isEmpty()) {
            item {
                Text(
                    stringResource(R.string.templates_empty),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        items(state.templates, key = { "template-${it.id}" }) { template ->
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(
                    template.title,
                    Modifier
                        .weight(1f)
                        .clickable {
                            newQuest(
                                Prefill(
                                    template.title,
                                    template.description,
                                    template.difficulty,
                                    template.roomId,
                                    template.steps,
                                ),
                            )
                        }.padding(vertical = 8.dp),
                )
                TextButton(onClick = { viewModel.deleteTemplate(template.id) }, enabled = !state.busy) {
                    Text(stringResource(R.string.action_delete))
                }
            }
        }
        item { HorizontalDivider() }
        item { Text(stringResource(R.string.maintenance_title), style = MaterialTheme.typography.titleMedium) }
        items(state.maintenance, key = { "maintenance-${it.key}" }) { task ->
            Column(
                Modifier
                    .fillMaxWidth()
                    .clickable {
                        newQuest(Prefill(task.title, task.description, task.difficulty, rrule = task.rrule))
                    }.padding(vertical = 6.dp),
            ) {
                Text("${task.emoji} ${task.title}")
                Text(task.description, style = MaterialTheme.typography.bodySmall)
            }
        }
    }
}

private fun LazyListScope.shopping(
    state: HouseholdState,
    viewModel: HouseholdViewModel,
) {
    item { Text(stringResource(R.string.shopping_title), style = MaterialTheme.typography.titleMedium) }
    item { Text(stringResource(R.string.shopping_hint), style = MaterialTheme.typography.bodySmall) }
    item {
        var name by remember { mutableStateOf("") }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = name,
                onValueChange = { name = it.take(MAX_ITEM_NAME) },
                label = { Text(stringResource(R.string.shopping_item)) },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            OutlinedButton(onClick = {
                viewModel.addItem(name)
                name = ""
            }, enabled = !state.busy && name.isNotBlank()) { Text(stringResource(R.string.action_add)) }
        }
    }
    items(state.shopping, key = { "shopping-${it.id}" }) { item ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(
                checked = item.checkedAt != null,
                onCheckedChange = { viewModel.check(item, it) },
                enabled = !state.busy,
            )
            Text(
                item.name,
                textDecoration = if (item.checkedAt != null) TextDecoration.LineThrough else null,
            )
        }
    }
    if (state.shopping.any { it.checkedAt != null }) {
        item {
            TextButton(onClick = viewModel::clearChecked, enabled = !state.busy) {
                Text(stringResource(R.string.shopping_clear))
            }
        }
    }
}

private fun LazyListScope.rooms(
    state: HouseholdState,
    viewModel: HouseholdViewModel,
) {
    item { Text(stringResource(R.string.rooms_title), style = MaterialTheme.typography.titleMedium) }
    items(state.rooms, key = { "room-${it.id}" }) { room ->
        var renaming by remember { mutableStateOf(false) }
        if (renaming) {
            RoomDialog(room, { renaming = false }) { name, emoji -> viewModel.renameRoom(room.id, name, emoji) }
        }
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(room.emoji, style = MaterialTheme.typography.headlineSmall)
            Column(
                Modifier
                    .weight(1f)
                    .padding(start = 12.dp),
            ) {
                Text(room.name)
                Text(
                    stringResource(roomState(room.state)),
                    style = MaterialTheme.typography.bodySmall,
                    color =
                        if (room.state == "wild") {
                            MaterialTheme.colorScheme.error
                        } else {
                            MaterialTheme.colorScheme.onSurfaceVariant
                        },
                )
            }
            TextButton(onClick = { renaming = true }, enabled = !state.busy) {
                Text(stringResource(R.string.room_rename))
            }
            TextButton(onClick = { viewModel.deleteRoom(room.id) }, enabled = !state.busy) {
                Text(stringResource(R.string.action_delete))
            }
        }
    }
    item {
        var name by remember { mutableStateOf("") }
        var emoji by remember { mutableStateOf("") }
        Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedTextField(
                value = emoji,
                onValueChange = { emoji = it.take(EMOJI_LENGTH) },
                label = { Text(stringResource(R.string.room_emoji)) },
                singleLine = true,
                modifier = Modifier.width(80.dp),
            )
            OutlinedTextField(
                value = name,
                onValueChange = { name = it.take(MAX_ROOM_NAME) },
                label = { Text(stringResource(R.string.room_name)) },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            OutlinedButton(onClick = {
                viewModel.addRoom(name, emoji)
                name = ""
                emoji = ""
            }, enabled = !state.busy && name.isNotBlank()) { Text(stringResource(R.string.action_add)) }
        }
    }
}

private const val EMOJI_LENGTH = 8

@Composable
private fun RoomDialog(
    room: Room,
    onDismiss: () -> Unit,
    onSave: (String, String) -> Unit,
) {
    var name by remember { mutableStateOf(room.name) }
    var emoji by remember { mutableStateOf(room.emoji) }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.room_rename)) },
        text = {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedTextField(
                    value = emoji,
                    onValueChange = { emoji = it.take(EMOJI_LENGTH) },
                    label = { Text(stringResource(R.string.room_emoji)) },
                    singleLine = true,
                    modifier = Modifier.width(80.dp),
                )
                OutlinedTextField(
                    value = name,
                    onValueChange = { name = it.take(MAX_ROOM_NAME) },
                    label = { Text(stringResource(R.string.room_name)) },
                    singleLine = true,
                    modifier = Modifier.weight(1f),
                )
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onSave(name, emoji)
            }, enabled = name.isNotBlank()) { Text(stringResource(R.string.action_save)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

fun roomState(state: String) =
    when (state) {
        "tidy" -> R.string.room_tidy
        "dusty" -> R.string.room_dusty
        "overgrown" -> R.string.room_overgrown
        else -> R.string.room_wild
    }
