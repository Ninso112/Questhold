// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.onboarding

import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.ServerCheck
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.FormScreen
import app.questhold.ui.UiError
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class ServerSetupState(
    val address: String = "",
    val busy: Boolean = false,
    val error: UiError? = null,
    val done: Boolean = false,
)

@HiltViewModel
class ServerSetupViewModel
    @Inject
    constructor(
        private val repository: AuthRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(ServerSetupState())
        val state = mutableState.asStateFlow()

        fun onAddress(address: String) = mutableState.update { it.copy(address = address, error = null) }

        fun connect() {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val check = repository.checkServer(state.value.address)
                if (check is ServerCheck.Ok) repository.useServer(check.url)
                mutableState.update {
                    it.copy(busy = false, error = check.error(), done = check is ServerCheck.Ok)
                }
            }
        }
    }

private fun ServerCheck.error(): UiError? =
    when (this) {
        is ServerCheck.Ok -> null
        ServerCheck.InvalidUrl -> UiError.Res(R.string.server_invalid_url)
        ServerCheck.HttpsRequired -> UiError.Res(R.string.server_https_required)
        ServerCheck.Unreachable -> UiError.Res(R.string.server_unreachable)
        ServerCheck.NotQuesthold -> UiError.Res(R.string.server_not_questhold)
        ServerCheck.AppTooOld -> UiError.Res(R.string.server_app_too_old)
        ServerCheck.ServerTooOld -> UiError.Res(R.string.server_too_old)
    }

@Composable
fun ServerSetupScreen(
    onDone: () -> Unit,
    onBack: (() -> Unit)? = null,
    viewModel: ServerSetupViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    LaunchedEffect(state.done) { if (state.done) onDone() }
    FormScreen(
        title = stringResource(R.string.server_title),
        subtitle = stringResource(R.string.server_subtitle),
        navigation = { onBack?.let { TextButton(onClick = it) { Text(stringResource(R.string.action_back)) } } },
    ) {
        OutlinedTextField(
            value = state.address,
            onValueChange = viewModel::onAddress,
            label = { Text(stringResource(R.string.server_address)) },
            placeholder = { Text(stringResource(R.string.server_address_example)) },
            singleLine = true,
            isError = state.error != null,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { viewModel.connect() }),
            modifier = Modifier.fillMaxWidth(),
        )
        ErrorText(state.error)
        BusyButton(stringResource(R.string.server_connect), state.busy, viewModel::connect)
    }
}
