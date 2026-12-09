// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import android.text.format.DateUtils
import android.text.format.Formatter
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.text.KeyboardOptions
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
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.text.input.PasswordVisualTransformation
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Backup
import app.questhold.data.BackupInput
import app.questhold.data.Outcome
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
import java.time.Instant
import javax.inject.Inject

const val MAX_BACKUP_KEEP = 90

data class BackupState(
    val backup: Backup? = null,
    val busy: Boolean = false,
    val error: UiError? = null,
)

/**
 * Checks the backup form; the problem's text, or the input to send. A blank [password] keeps the
 * stored one unless [clearPassword].
 */
fun backupInput(
    enabled: Boolean,
    url: String,
    username: String,
    password: String,
    clearPassword: Boolean,
    keep: String,
): Pair<Int?, BackupInput?> {
    val copies = keep.toIntOrNull()
    val address = url.trim()
    return when {
        copies == null || copies !in 1..MAX_BACKUP_KEEP -> R.string.backup_keep_invalid to null
        enabled && address.isEmpty() -> R.string.backup_url_missing to null
        address.isNotEmpty() && !address.startsWith("https://") && !address.startsWith("http://") ->
            R.string.backup_url_invalid to null
        else ->
            null to
                BackupInput(
                    webdavEnabled = enabled,
                    url = address.ifEmpty { null },
                    username = username.trim().ifEmpty { null },
                    password = if (clearPassword) "" else password.ifEmpty { null },
                    keep = copies,
                )
    }
}

@HiltViewModel
class BackupViewModel
    @Inject
    constructor(
        private val api: Api,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(BackupState())
        val state = mutableState.asStateFlow()

        fun refresh() = run { api.backup() }

        fun save(input: Pair<Int?, BackupInput?>) {
            val (problem, body) = input
            if (body == null) {
                mutableState.update { it.copy(error = problem?.let(UiError::Res)) }
                return
            }
            run { api.updateBackup(body) }
        }

        fun runNow() = run { api.runBackup() }

        private fun run(call: suspend () -> Backup) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = outcome { call() }
                mutableState.update {
                    it.copy(
                        busy = false,
                        error = result.error(),
                        backup = (result as? Outcome.Ok)?.value ?: it.backup,
                    )
                }
            }
        }
    }

@Composable
fun BackupScreen(
    onBack: () -> Unit,
    viewModel: BackupViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.backup_title), onBack = onBack) {
        Text(stringResource(R.string.backup_hint), style = MaterialTheme.typography.bodySmall)
        ErrorText(state.error)
        val backup = state.backup ?: return@SubScreen
        LastRun(backup)
        BackupForm(backup, state.busy, viewModel::save)
        OutlinedButton(onClick = viewModel::runNow, enabled = !state.busy) {
            Text(stringResource(R.string.backup_run))
        }
        if (backup.local.isNotEmpty()) {
            Text(stringResource(R.string.backup_local), style = MaterialTheme.typography.titleMedium)
            val context = LocalContext.current
            backup.local.forEach {
                Text(
                    stringResource(
                        R.string.backup_copy,
                        relative(it.createdAt),
                        Formatter.formatShortFileSize(context, it.sizeBytes),
                    ),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

@Composable
private fun LastRun(backup: Backup) {
    val run = backup.lastRun
    val text =
        when {
            run == null -> stringResource(R.string.backup_never)
            !run.ok -> stringResource(R.string.backup_failed, relative(run.at), run.error.orEmpty())
            run.uploaded -> stringResource(R.string.backup_uploaded, relative(run.at))
            else -> stringResource(R.string.backup_local_only, relative(run.at))
        }
    Text(
        text,
        color = if (run?.ok == false) MaterialTheme.colorScheme.error else MaterialTheme.colorScheme.onSurface,
    )
}

@Composable
private fun BackupForm(
    backup: Backup,
    busy: Boolean,
    onSave: (Pair<Int?, BackupInput?>) -> Unit,
) {
    var enabled by remember(backup) { mutableStateOf(backup.webdav.enabled) }
    var url by remember(backup) { mutableStateOf(backup.webdav.url.orEmpty()) }
    var username by remember(backup) { mutableStateOf(backup.webdav.username.orEmpty()) }
    var password by remember(backup) { mutableStateOf("") }
    var clearPassword by remember(backup) { mutableStateOf(false) }
    var keep by remember(backup) { mutableStateOf(backup.keep.toString()) }
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(value = enabled, enabled = !busy, role = Role.Switch, onValueChange = { enabled = it }),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(R.string.backup_webdav), Modifier.weight(1f))
        Switch(checked = enabled, onCheckedChange = null, enabled = !busy)
    }
    OutlinedTextField(
        value = url,
        onValueChange = { url = it },
        label = { Text(stringResource(R.string.backup_url)) },
        placeholder = { Text("https://cloud.example.org/remote.php/dav/files/me/Questhold/") },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Uri),
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    OutlinedTextField(
        value = username,
        onValueChange = { username = it },
        label = { Text(stringResource(R.string.backup_username)) },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    OutlinedTextField(
        value = password,
        onValueChange = {
            password = it
            clearPassword = false
        },
        label = { Text(stringResource(R.string.backup_password)) },
        supportingText = {
            if (backup.webdav.passwordSet && !clearPassword) Text(stringResource(R.string.backup_password_kept))
        },
        visualTransformation = PasswordVisualTransformation(),
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Password),
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    if (backup.webdav.passwordSet && !clearPassword) {
        OutlinedButton(onClick = { clearPassword = true }, enabled = !busy) {
            Text(stringResource(R.string.backup_password_remove))
        }
    }
    OutlinedTextField(
        value = keep,
        onValueChange = { keep = it.filter(Char::isDigit) },
        label = { Text(stringResource(R.string.backup_keep)) },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    BusyButton(stringResource(R.string.backup_save), busy) {
        onSave(backupInput(enabled, url, username, password, clearPassword, keep))
    }
}

private fun relative(instant: String): String =
    DateUtils
        .getRelativeTimeSpanString(
            Instant.parse(instant).toEpochMilli(),
            System.currentTimeMillis(),
            DateUtils.MINUTE_IN_MILLIS,
        ).toString()
