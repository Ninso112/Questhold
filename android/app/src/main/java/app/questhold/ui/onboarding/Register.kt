// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.onboarding

import androidx.annotation.StringRes
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.compose.ui.text.input.VisualTransformation
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.BuildConfig
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.RegisterRequest
import app.questhold.data.ServerCheck
import app.questhold.data.appLanguage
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

enum class Field { Username, DisplayName, Password, Email, Code }

/** Which code the server wants: the one-time setup code, an invite code, or none (open sign-up). */
enum class CodeKind { Setup, Invite, Optional }

data class RegisterForm(
    val username: String = "",
    val displayName: String = "",
    val password: String = "",
    val email: String = "",
    val code: String = "",
)

private val USERNAME = Regex("^[A-Za-z0-9_.-]{3,32}$")
private const val PASSWORD_MIN = 10
private const val PASSWORD_MAX = 256
private const val DISPLAY_NAME_MAX = 40

/** Client-side checks mirroring the API's rules, so most mistakes show next to their field. */
fun validate(
    form: RegisterForm,
    codeKind: CodeKind,
): Map<Field, Int> =
    buildMap {
        if (!USERNAME.matches(form.username.trim())) put(Field.Username, R.string.register_username_rule)
        if (form.displayName.isBlank() || form.displayName.trim().length > DISPLAY_NAME_MAX) {
            put(Field.DisplayName, R.string.register_display_name_rule)
        }
        if (form.password.length !in PASSWORD_MIN..PASSWORD_MAX) put(Field.Password, R.string.register_password_rule)
        if (form.email.isNotBlank() && !form.email.trim().matches(Regex("^[^@\\s]+@[^@\\s]+$"))) {
            put(Field.Email, R.string.register_email_rule)
        }
        if (codeKind != CodeKind.Optional && form.code.isBlank()) put(Field.Code, R.string.register_code_missing)
    }

data class RegisterState(
    val form: RegisterForm = RegisterForm(),
    val codeKind: CodeKind = CodeKind.Invite,
    val fieldErrors: Map<Field, Int> = emptyMap(),
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class RegisterViewModel
    @Inject
    constructor(
        private val repository: AuthRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(RegisterState())
        val state = mutableState.asStateFlow()

        init {
            viewModelScope.launch {
                val check = repository.checkCurrentServer()
                if (check is ServerCheck.Ok) {
                    val kind =
                        when {
                            check.meta.setupRequired -> CodeKind.Setup
                            check.meta.registration == "open" -> CodeKind.Optional
                            else -> CodeKind.Invite
                        }
                    mutableState.update { it.copy(codeKind = kind) }
                }
            }
        }

        fun edit(change: (RegisterForm) -> RegisterForm) =
            mutableState.update { it.copy(form = change(it.form), fieldErrors = emptyMap(), error = null) }

        fun register() {
            val current = state.value
            if (current.busy) return
            val errors = validate(current.form, current.codeKind)
            if (errors.isNotEmpty()) {
                mutableState.update { it.copy(fieldErrors = errors) }
                return
            }
            val form = current.form
            val code = form.code.trim().takeIf { it.isNotEmpty() }
            val request =
                RegisterRequest(
                    username = form.username.trim(),
                    password = form.password,
                    displayName = form.displayName.trim(),
                    locale = appLanguage().substringBefore('-').takeIf { it in BuildConfig.LANGUAGES } ?: "en",
                    email = form.email.trim().takeIf { it.isNotEmpty() },
                    inviteCode = code.takeIf { current.codeKind != CodeKind.Setup },
                    setupCode = code.takeIf { current.codeKind == CodeKind.Setup },
                )
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = repository.register(request)
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

@Composable
fun RegisterScreen(
    onBack: () -> Unit,
    viewModel: RegisterViewModel = hiltViewModel(),
) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val form = state.form
    FormScreen(
        title = stringResource(R.string.register_title),
        subtitle = stringResource(R.string.register_subtitle),
        navigation = { TextButton(onClick = onBack) { Text(stringResource(R.string.action_back)) } },
    ) {
        val codeLabel =
            when (state.codeKind) {
                CodeKind.Setup -> R.string.register_setup_code
                CodeKind.Invite -> R.string.register_invite_code
                CodeKind.Optional -> R.string.register_invite_code_optional
            }
        FormField(form.code, { v -> viewModel.edit { it.copy(code = v) } }, codeLabel, state.fieldErrors[Field.Code])
        FormField(
            form.username,
            { v -> viewModel.edit { it.copy(username = v) } },
            R.string.register_username,
            state.fieldErrors[Field.Username],
        )
        FormField(
            form.displayName,
            { v -> viewModel.edit { it.copy(displayName = v) } },
            R.string.register_display_name,
            state.fieldErrors[Field.DisplayName],
            capitalization = KeyboardCapitalization.Words,
        )
        FormField(
            form.password,
            { v -> viewModel.edit { it.copy(password = v) } },
            R.string.field_password,
            state.fieldErrors[Field.Password],
            keyboardType = KeyboardType.Password,
        )
        FormField(
            form.email,
            { v -> viewModel.edit { it.copy(email = v) } },
            R.string.register_email,
            state.fieldErrors[Field.Email],
            keyboardType = KeyboardType.Email,
        )
        ErrorText(state.error)
        BusyButton(stringResource(R.string.register_action), state.busy, viewModel::register)
    }
}

@Composable
private fun FormField(
    value: String,
    onChange: (String) -> Unit,
    @StringRes label: Int,
    @StringRes error: Int?,
    keyboardType: KeyboardType = KeyboardType.Text,
    capitalization: KeyboardCapitalization = KeyboardCapitalization.None,
) {
    val password = keyboardType == KeyboardType.Password
    OutlinedTextField(
        value = value,
        onValueChange = onChange,
        label = { Text(stringResource(label)) },
        supportingText = error?.let { { Text(stringResource(it)) } },
        isError = error != null,
        singleLine = true,
        visualTransformation = if (password) PasswordVisualTransformation() else VisualTransformation.None,
        keyboardOptions =
            KeyboardOptions(
                keyboardType = keyboardType,
                capitalization = capitalization,
                imeAction = ImeAction.Next,
            ),
        modifier = Modifier.fillMaxWidth(),
    )
}
