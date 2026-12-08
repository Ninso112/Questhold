// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.selectable
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.RadioButton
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
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Outcome
import app.questhold.data.PartyStyle
import app.questhold.data.StyleInput
import app.questhold.data.StylePreset
import app.questhold.data.StylePreviewRequest
import app.questhold.data.outcome
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

const val MAX_INSTRUCTIONS = 2000

data class StyleState(
    val presets: List<StylePreset> = emptyList(),
    val presetId: String = "",
    val instructions: String = "",
    val mode: String = "append",
    val inherited: Boolean = true,
    val loaded: Boolean = false,
    val busy: Boolean = false,
    val error: UiError? = null,
    /** Example story or chronicle in the chosen style. */
    val preview: String? = null,
    val retold: Int? = null,
) {
    fun input() = StyleInput(presetId, instructions.trim().ifEmpty { null }, mode)
}

/** Party admins choose how the AI narrates; the screen talks to the API directly (nothing to cache). */
@HiltViewModel
class StyleViewModel
    @Inject
    constructor(
        private val api: Api,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(StyleState())
        val state = mutableState.asStateFlow()

        fun load() {
            if (state.value.loaded) return
            run {
                val result = outcome { api.stylePresets().items to api.partyStyle() }
                if (result is Outcome.Ok) {
                    val (presets, style) = result.value
                    mutableState.update { it.copy(presets = presets, loaded = true).with(style) }
                }
                result
            }
        }

        fun edit(change: (StyleState) -> StyleState) = mutableState.update { change(it).copy(error = null) }

        fun previewStory() =
            preview { api.previewStory(StylePreviewRequest(it)).story.let { s -> "${s.title}\n\n${s.text}" } }

        fun previewChronicle() = preview { api.previewChronicle(StylePreviewRequest(it)).text }

        fun save() = apply { api.setPartyStyle(state.value.input()) }

        fun reset() = apply { api.resetPartyStyle() }

        fun retell() =
            run {
                val result = outcome { api.retell() }
                if (result is Outcome.Ok) mutableState.update { it.copy(retold = result.value.queued) }
                result
            }

        private fun preview(call: suspend (StyleInput) -> String) {
            if (state.value.instructions
                    .trim()
                    .length > MAX_INSTRUCTIONS
            ) {
                mutableState.update { it.copy(error = UiError.Res(R.string.style_instructions_too_long)) }
                return
            }
            run {
                val result = outcome { call(state.value.input()) }
                if (result is Outcome.Ok) mutableState.update { it.copy(preview = result.value) }
                result
            }
        }

        private fun apply(call: suspend () -> PartyStyle) =
            run {
                val result = outcome(call)
                if (result is Outcome.Ok) mutableState.update { it.with(result.value) }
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

        private fun StyleState.with(style: PartyStyle) =
            copy(
                presetId = style.presetId,
                instructions = style.customInstructions.orEmpty(),
                mode = style.customMode ?: "append",
                inherited = style.inherited,
            )
    }

@Composable
fun StyleScreen(
    onBack: () -> Unit,
    viewModel: StyleViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.load() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    var confirmRetell by remember { mutableStateOf(false) }
    SubScreen(title = stringResource(R.string.style_title), onBack = onBack) {
        ErrorText(state.error)
        if (!state.loaded) {
            BusyButton(stringResource(R.string.action_retry), state.busy, viewModel::load)
            return@SubScreen
        }
        Text(stringResource(if (state.inherited) R.string.style_inherited else R.string.style_custom))
        state.presets.forEach { preset ->
            Row(
                Modifier.fillMaxWidth().selectable(
                    selected = state.presetId == preset.id,
                    onClick = { viewModel.edit { it.copy(presetId = preset.id) } },
                    role = Role.RadioButton,
                ),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                RadioButton(selected = state.presetId == preset.id, onClick = null)
                Column(Modifier.padding(start = 8.dp)) {
                    Text(preset.name, style = MaterialTheme.typography.titleMedium)
                    Text(preset.description, style = MaterialTheme.typography.bodyMedium)
                }
            }
        }
        OutlinedTextField(
            value = state.instructions,
            onValueChange = { value -> viewModel.edit { it.copy(instructions = value) } },
            label = { Text(stringResource(R.string.style_instructions)) },
            supportingText = { Text("${state.instructions.length} / $MAX_INSTRUCTIONS") },
            isError = state.instructions.length > MAX_INSTRUCTIONS,
            minLines = 3,
            modifier = Modifier.fillMaxWidth(),
        )
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            val modes = listOf("append" to R.string.style_mode_append, "replace" to R.string.style_mode_replace)
            modes.forEach { (mode, label) ->
                FilterChip(
                    selected = state.mode == mode,
                    onClick = { viewModel.edit { it.copy(mode = mode) } },
                    label = { Text(stringResource(label)) },
                )
            }
        }
        Text(stringResource(R.string.style_preview_hint), style = MaterialTheme.typography.bodySmall)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            OutlinedButton(onClick = viewModel::previewStory, enabled = !state.busy) {
                Text(stringResource(R.string.style_preview_story))
            }
            OutlinedButton(onClick = viewModel::previewChronicle, enabled = !state.busy) {
                Text(stringResource(R.string.style_preview_chronicle))
            }
        }
        state.preview?.let {
            Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.tertiaryContainer)) {
                Text(it, Modifier.padding(16.dp), style = MaterialTheme.typography.bodyLarge)
            }
        }
        BusyButton(stringResource(R.string.action_save), state.busy, viewModel::save)
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = viewModel::reset, enabled = !state.busy && !state.inherited) {
                Text(stringResource(R.string.style_reset))
            }
            TextButton(
                onClick = { confirmRetell = true },
                enabled = !state.busy,
            ) { Text(stringResource(R.string.style_retell)) }
        }
        state.retold?.let { Text(pluralStringResource(R.plurals.style_retold, it, it)) }
    }
    if (confirmRetell) {
        AlertDialog(
            onDismissRequest = { confirmRetell = false },
            title = { Text(stringResource(R.string.style_retell)) },
            text = { Text(stringResource(R.string.style_retell_text)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmRetell = false
                    viewModel.retell()
                }) { Text(stringResource(R.string.style_retell_confirm)) }
            },
            dismissButton = {
                TextButton(
                    onClick = { confirmRetell = false },
                ) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
}
