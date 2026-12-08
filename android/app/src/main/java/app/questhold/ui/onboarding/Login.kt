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
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.AuthRepository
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

data class LoginState(
    val login: String = "",
    val password: String = "",
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class LoginViewModel
    @Inject
    constructor(
        private val repository: AuthRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(LoginState())
        val state = mutableState.asStateFlow()

        fun onLogin(login: String) = mutableState.update { it.copy(login = login, error = null) }

        fun onPassword(password: String) = mutableState.update { it.copy(password = password, error = null) }

        /** On success the session appears and the app leaves the sign-in screens by itself. */
        fun signIn() {
            val current = state.value
            if (current.busy) return
            if (current.login.isBlank() || current.password.isEmpty()) {
                mutableState.update { it.copy(error = UiError.Res(R.string.login_missing)) }
                return
            }
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = repository.login(current.login, current.password)
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

@Composable
fun LoginScreen(
    onRegister: () -> Unit,
    onChangeServer: () -> Unit,
    viewModel: LoginViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    FormScreen(
        title = stringResource(R.string.login_title),
        subtitle = stringResource(R.string.login_subtitle),
    ) {
        OutlinedTextField(
            value = state.login,
            onValueChange = viewModel::onLogin,
            label = { Text(stringResource(R.string.login_name)) },
            singleLine = true,
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Email, imeAction = ImeAction.Next),
            modifier = Modifier.fillMaxWidth(),
        )
        OutlinedTextField(
            value = state.password,
            onValueChange = viewModel::onPassword,
            label = { Text(stringResource(R.string.field_password)) },
            singleLine = true,
            visualTransformation = PasswordVisualTransformation(),
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password, imeAction = ImeAction.Go),
            keyboardActions = KeyboardActions(onGo = { viewModel.signIn() }),
            modifier = Modifier.fillMaxWidth(),
        )
        ErrorText(state.error)
        BusyButton(stringResource(R.string.login_action), state.busy, viewModel::signIn)
        TextButton(onClick = onRegister, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.login_to_register))
        }
        TextButton(onClick = onChangeServer, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.login_change_server))
        }
    }
}
