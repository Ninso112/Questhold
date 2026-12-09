// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.questhold.R
import app.questhold.data.Quest
import app.questhold.data.Room
import app.questhold.ui.appLocale
import java.time.DayOfWeek
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle

/** Room, steps, the quest it waits for and its time window (ADR 0016). */
@Composable
fun HouseholdFields(
    form: QuestForm,
    rooms: List<Room>,
    openQuests: List<Quest>,
    edit: ((QuestForm) -> QuestForm) -> Unit,
) {
    if (rooms.isNotEmpty()) {
        Text(stringResource(R.string.quest_room), style = MaterialTheme.typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = form.roomId == null,
                onClick = { edit { it.copy(roomId = null) } },
                label = { Text(stringResource(R.string.quest_room_none)) },
            )
            rooms.forEach { room ->
                FilterChip(
                    selected = form.roomId == room.id,
                    onClick = { edit { it.copy(roomId = room.id) } },
                    label = { Text("${room.emoji} ${room.name}") },
                )
            }
        }
    }
    StepsField(form, edit)
    BlockerField(form.blockedBy, openQuests) { value -> edit { it.copy(blockedBy = value) } }
    WindowField(form.window) { value -> edit { it.copy(window = value) } }
}

@Composable
private fun StepsField(
    form: QuestForm,
    edit: ((QuestForm) -> QuestForm) -> Unit,
) {
    Text(stringResource(R.string.quest_steps), style = MaterialTheme.typography.titleSmall)
    if (form.stepsLocked) {
        Text(stringResource(R.string.quest_steps_locked), style = MaterialTheme.typography.bodySmall)
        form.steps.forEach { Text("• $it") }
        return
    }
    form.steps.forEachIndexed { index, step ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            OutlinedTextField(
                value = step,
                onValueChange = { value ->
                    edit { it.copy(steps = it.steps.toMutableList().apply { set(index, value) }) }
                },
                label = { Text(stringResource(R.string.quest_step_n, index + 1)) },
                singleLine = true,
                modifier = Modifier.weight(1f),
            )
            TextButton(onClick = {
                edit { it.copy(steps = it.steps.filterIndexed { i, _ -> i != index }) }
            }) { Text(stringResource(R.string.action_remove)) }
        }
    }
    if (form.steps.size < MAX_STEPS) {
        OutlinedButton(onClick = { edit { it.copy(steps = it.steps + "") } }) {
            Text(stringResource(R.string.quest_step_add))
        }
    }
}

@Composable
private fun BlockerField(
    blockedBy: String?,
    openQuests: List<Quest>,
    onChange: (String?) -> Unit,
) {
    if (openQuests.isEmpty() && blockedBy == null) return
    var open by remember { mutableStateOf(false) }
    val none = stringResource(R.string.quest_blocked_none)
    Text(stringResource(R.string.quest_blocked_by), style = MaterialTheme.typography.titleSmall)
    Box {
        OutlinedButton(onClick = { open = true }) {
            Text(openQuests.firstOrNull { it.id == blockedBy }?.displayTitle ?: none)
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            (listOf(null to none) + openQuests.map { it.id to it.displayTitle }).forEach { (id, label) ->
                DropdownMenuItem(text = { Text(label) }, onClick = {
                    onChange(id)
                    open = false
                })
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun WindowField(
    window: QuestWindow?,
    onChange: (QuestWindow?) -> Unit,
) {
    Text(stringResource(R.string.quest_window), style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(
            selected = window == null,
            onClick = { onChange(null) },
            label = { Text(stringResource(R.string.quest_window_always)) },
        )
        FilterChip(
            selected = window != null,
            onClick = { if (window == null) onChange(QuestWindow()) },
            label = { Text(stringResource(R.string.quest_window_some)) },
        )
    }
    if (window == null) return
    val locale = appLocale()
    val format = DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale)
    var pick by remember { mutableStateOf<Boolean?>(null) }
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        OutlinedButton(onClick = { pick = true }) { Text(window.start.format(format)) }
        Text("–")
        OutlinedButton(onClick = { pick = false }) { Text(window.end.format(format)) }
    }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        DayOfWeek.entries.forEach { day ->
            FilterChip(
                selected = day in window.days,
                onClick = {
                    onChange(window.copy(days = if (day in window.days) window.days - day else window.days + day))
                },
                label = { Text(day.getDisplayName(TextStyle.SHORT, locale)) },
            )
        }
    }
    pick?.let { start ->
        val initial = if (start) window.start else window.end
        val picker = rememberTimePickerState(initial.hour, initial.minute)
        AlertDialog(
            onDismissRequest = { pick = null },
            confirmButton = {
                TextButton(onClick = {
                    val time = LocalTime.of(picker.hour, picker.minute)
                    onChange(if (start) window.copy(start = time) else window.copy(end = time))
                    pick = null
                }) { Text(stringResource(R.string.action_ok)) }
            },
            dismissButton = {
                TextButton(onClick = { pick = null }) { Text(stringResource(R.string.action_cancel)) }
            },
            text = { TimePicker(picker) },
        )
    }
}
