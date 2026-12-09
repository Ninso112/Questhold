// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.ui.onboarding.validPassword
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class AccountState(
    val busy: Boolean = false,
    val error: UiError? = null,
    val passwordChanged: Boolean = false,
)

@HiltViewModel
class AccountViewModel
    @Inject
    constructor(
        private val auth: AuthRepository,
        private val party: PartyRepository,
    ) : ViewModel() {
        val inParty = party.me.map { it?.partyId != null }.stateIn(viewModelScope, SharingStarted.Eagerly, false)
        private val mutableState = MutableStateFlow(AccountState())
        val state = mutableState.asStateFlow()

        /** False when the new password breaks the rules; the form then keeps its input. */
        fun changePassword(
            current: String,
            new: String,
        ): Boolean {
            if (!validPassword(new)) {
                mutableState.update { it.copy(error = UiError.Res(R.string.register_password_rule)) }
                return false
            }
            run {
                val result = auth.changePassword(current, new)
                if (result is Outcome.Ok) mutableState.update { it.copy(passwordChanged = true) }
                result
            }
            return true
        }

        /** The app follows by itself: without a party to the party setup, without a session to the sign-in. */
        fun leaveParty() = run { party.leaveParty() }

        fun deleteAccount(password: String) = run { auth.deleteAccount(password) }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null, passwordChanged = false) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** The account itself: its password, leaving the party and deleting it. */
@Composable
fun AccountScreen(
    onBack: () -> Unit,
    viewModel: AccountViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val inParty by viewModel.inParty.collectAsStateWithLifecycle()
    var confirmLeave by remember { mutableStateOf(false) }
    var confirmDelete by remember { mutableStateOf(false) }
    SubScreen(title = stringResource(R.string.account_title), onBack = onBack) {
        ErrorText(state.error)
        PasswordForm(state, viewModel::changePassword)
        if (inParty) {
            HorizontalDivider()
            Text(stringResource(R.string.account_leave_hint), style = MaterialTheme.typography.bodySmall)
            OutlinedButton(onClick = { confirmLeave = true }, enabled = !state.busy) {
                Text(stringResource(R.string.account_leave))
            }
        }
        HorizontalDivider()
        Text(stringResource(R.string.account_delete_hint), style = MaterialTheme.typography.bodySmall)
        OutlinedButton(onClick = { confirmDelete = true }, enabled = !state.busy) {
            Text(stringResource(R.string.account_delete), color = MaterialTheme.colorScheme.error)
        }
    }
    if (confirmLeave) {
        AlertDialog(
            onDismissRequest = { confirmLeave = false },
            title = { Text(stringResource(R.string.account_leave)) },
            text = { Text(stringResource(R.string.account_leave_confirm)) },
            confirmButton = {
                TextButton(onClick = {
                    confirmLeave = false
                    viewModel.leaveParty()
                }) { Text(stringResource(R.string.account_leave)) }
            },
            dismissButton = {
                TextButton(onClick = { confirmLeave = false }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
    if (confirmDelete) DeleteDialog({ confirmDelete = false }, viewModel::deleteAccount)
}

@Composable
private fun PasswordField(
    value: String,
    label: Int,
    onChange: (String) -> Unit,
) = OutlinedTextField(
    value = value,
    onValueChange = onChange,
    label = { Text(stringResource(label)) },
    singleLine = true,
    visualTransformation = PasswordVisualTransformation(),
    keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
    modifier = Modifier.fillMaxWidth(),
)

@Composable
private fun PasswordForm(
    state: AccountState,
    onChange: (String, String) -> Boolean,
) {
    var current by remember { mutableStateOf("") }
    var new by remember { mutableStateOf("") }
    Text(stringResource(R.string.account_password), style = MaterialTheme.typography.titleMedium)
    PasswordField(current, R.string.account_password_current) { current = it }
    PasswordField(new, R.string.account_password_new) { new = it }
    if (state.passwordChanged) {
        Text(stringResource(R.string.account_password_changed), color = MaterialTheme.colorScheme.primary)
    }
    BusyButton(stringResource(R.string.account_password_change), state.busy) {
        if (current.isNotEmpty() && onChange(current, new)) {
            current = ""
            new = ""
        }
    }
}

@Composable
private fun DeleteDialog(
    onDismiss: () -> Unit,
    onDelete: (String) -> Unit,
) {
    var password by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.account_delete)) },
        text = {
            Column {
                Text(stringResource(R.string.account_delete_confirm))
                PasswordField(password, R.string.field_password) { password = it }
            }
        },
        confirmButton = {
            TextButton(onClick = {
                onDismiss()
                onDelete(password)
            }, enabled = password.isNotEmpty()) {
                Text(stringResource(R.string.account_delete), color = MaterialTheme.colorScheme.error)
            }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}
