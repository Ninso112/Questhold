// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.onboarding

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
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

        /** With the code a party admin issued; signs in with the new password. False keeps the dialog open. */
        fun reset(
            username: String,
            code: String,
            password: String,
        ): Boolean {
            if (state.value.busy) return false
            val problem =
                when {
                    username.isBlank() || code.isBlank() -> R.string.reset_missing
                    !validPassword(password) -> R.string.register_password_rule
                    else -> null
                }
            if (problem != null) {
                mutableState.update { it.copy(error = UiError.Res(problem)) }
                return false
            }
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = repository.resetPassword(username, code, password)
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
            return true
        }
    }

@Composable
fun LoginScreen(
    onRegister: () -> Unit,
    onChangeServer: () -> Unit,
    viewModel: LoginViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    var resetting by remember { mutableStateOf(false) }
    if (resetting) ResetDialog(state.login, state.error, { resetting = false }, viewModel::reset)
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
        TextButton(onClick = { resetting = true }, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.reset_action))
        }
        TextButton(onClick = onRegister, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.login_to_register))
        }
        TextButton(onClick = onChangeServer, modifier = Modifier.fillMaxWidth()) {
            Text(stringResource(R.string.login_change_server))
        }
    }
}

@Composable
private fun ResetDialog(
    login: String,
    error: UiError?,
    onDismiss: () -> Unit,
    onReset: (String, String, String) -> Boolean,
) {
    var username by remember { mutableStateOf(login) }
    var code by remember { mutableStateOf("") }
    var password by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.reset_title)) },
        text = {
            Column {
                Text(stringResource(R.string.reset_hint), style = MaterialTheme.typography.bodySmall)
                OutlinedTextField(
                    value = username,
                    onValueChange = { username = it },
                    label = { Text(stringResource(R.string.register_username)) },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = code,
                    onValueChange = { code = it },
                    label = { Text(stringResource(R.string.reset_code)) },
                    singleLine = true,
                )
                OutlinedTextField(
                    value = password,
                    onValueChange = { password = it },
                    label = { Text(stringResource(R.string.account_password_new)) },
                    supportingText = { Text(stringResource(R.string.register_password_rule)) },
                    singleLine = true,
                    visualTransformation = PasswordVisualTransformation(),
                    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
                )
                ErrorText(error)
            }
        },
        confirmButton = {
            TextButton(onClick = { if (onReset(username, code, password)) onDismiss() }) {
                Text(stringResource(R.string.reset_confirm))
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
