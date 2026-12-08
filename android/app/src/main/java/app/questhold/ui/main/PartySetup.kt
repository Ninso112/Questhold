// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.main

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Outcome
import app.questhold.data.Party
import app.questhold.data.PartyRepository
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.FormScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class PartySetupState(
    val name: String = "",
    val code: String = "",
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class PartySetupViewModel
    @Inject
    constructor(
        private val repository: PartyRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(PartySetupState())
        val state = mutableState.asStateFlow()

        fun onName(name: String) = mutableState.update { it.copy(name = name, error = null) }

        fun onCode(code: String) = mutableState.update { it.copy(code = code, error = null) }

        fun create() = run(state.value.name, R.string.party_name_missing) { repository.createParty(it) }

        fun join() = run(state.value.code, R.string.register_code_missing) { repository.joinParty(it) }

        /** On success the profile gets a party and the app moves on by itself. */
        private fun run(
            input: String,
            missing: Int,
            call: suspend (String) -> Outcome<Party>,
        ) {
            if (state.value.busy) return
            if (input.isBlank()) {
                mutableState.update { it.copy(error = UiError.Res(missing)) }
                return
            }
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call(input)
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

@Composable
fun PartySetupScreen(viewModel: PartySetupViewModel = hiltViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    FormScreen(
        title = stringResource(R.string.party_setup_title),
        subtitle = stringResource(R.string.party_setup_subtitle),
    ) {
        Text(stringResource(R.string.party_join_heading), style = MaterialTheme.typography.titleLarge)
        OutlinedTextField(
            value = state.code,
            onValueChange = viewModel::onCode,
            label = { Text(stringResource(R.string.register_invite_code)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        BusyButton(stringResource(R.string.party_join), state.busy, viewModel::join)
        HorizontalDivider()
        Text(stringResource(R.string.party_create_heading), style = MaterialTheme.typography.titleLarge)
        OutlinedTextField(
            value = state.name,
            onValueChange = viewModel::onName,
            label = { Text(stringResource(R.string.party_name)) },
            singleLine = true,
            modifier = Modifier.fillMaxWidth(),
        )
        BusyButton(stringResource(R.string.party_create), state.busy, viewModel::create)
        ErrorText(state.error)
    }
}
