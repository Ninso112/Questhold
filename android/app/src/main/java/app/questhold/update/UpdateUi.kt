// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.update

import android.content.Intent
import android.provider.Settings
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.selection.selectableGroup
import androidx.compose.foundation.selection.toggleable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.RadioButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.key
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.BuildConfig
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.ServerCheck
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.launch
import javax.inject.Inject

@HiltViewModel
class UpdateViewModel
    @Inject
    constructor(
        private val updater: Updater,
        private val auth: AuthRepository,
    ) : ViewModel() {
        val state = updater.state
        val prefs = updater.prefs
        val enabled = updater.enabled

        /** Too old for the server, or the server too old for the app; null when all is well. */
        private val mutableCompat = MutableStateFlow<ServerCheck?>(null)
        val compat = mutableCompat.asStateFlow()

        /** Asks for the "install unknown apps" permission before the first update. */
        private val mutableNeedsPermission = MutableStateFlow(false)
        val needsPermission = mutableNeedsPermission.asStateFlow()

        fun onStart() {
            viewModelScope.launch {
                val check = auth.checkCurrentServer()
                mutableCompat.value = check.takeIf { it == ServerCheck.AppTooOld || it == ServerCheck.ServerTooOld }
                if (check == ServerCheck.AppTooOld) updater.check(asked = true) else updater.checkIfDue()
            }
        }

        fun checkNow() {
            viewModelScope.launch { updater.check(asked = true) }
        }

        fun dismissCompat() {
            mutableCompat.value = null
        }

        fun later(update: Update) = updater.postpone(update)

        fun close() = updater.reset()

        fun update(update: Update) {
            if (!updater.canInstall()) {
                mutableNeedsPermission.value = true
                return
            }
            mutableNeedsPermission.value = false
            viewModelScope.launch { updater.download(update)?.let { updater.install(it) } }
        }

        fun install(update: UpdateState.Ready) {
            if (!updater.canInstall()) {
                mutableNeedsPermission.value = true
                return
            }
            viewModelScope.launch { updater.install(update.file) }
        }

        fun permissionHandled() {
            mutableNeedsPermission.value = false
        }

        fun settingsChanged() = updater.schedule()
    }

/** The update and compatibility dialogs, shown above every screen. */
@Composable
fun UpdatePrompt(viewModel: UpdateViewModel = hiltViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    val compat by viewModel.compat.collectAsStateWithLifecycle()
    val needsPermission by viewModel.needsPermission.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { viewModel.onStart() }

    when {
        needsPermission -> PermissionDialog(onDone = viewModel::permissionHandled)
        compat != null -> CompatDialog(compat == ServerCheck.AppTooOld, viewModel::dismissCompat)
        else -> UpdateDialog(state, viewModel)
    }
}

@Composable
private fun UpdateDialog(
    state: UpdateState,
    viewModel: UpdateViewModel,
) {
    when (state) {
        is UpdateState.Available ->
            if (state.asked || state.update.versionCode > viewModel.prefs.dismissedCode) {
                AlertDialog(
                    onDismissRequest = { viewModel.later(state.update) },
                    title = { Text(stringResource(R.string.update_available_title, state.update.versionName)) },
                    text = {
                        Text(
                            state.update.notes.ifBlank { stringResource(R.string.update_no_notes) },
                            Modifier.heightIn(max = 320.dp).verticalScroll(rememberScrollState()),
                        )
                    },
                    confirmButton = {
                        TextButton(
                            onClick = { viewModel.update(state.update) },
                        ) { Text(stringResource(R.string.update_install)) }
                    },
                    dismissButton = {
                        TextButton(
                            onClick = { viewModel.later(state.update) },
                        ) { Text(stringResource(R.string.update_later)) }
                    },
                )
            }
        is UpdateState.Downloading ->
            AlertDialog(
                onDismissRequest = {},
                title = { Text(stringResource(R.string.update_downloading, state.update.versionName)) },
                text = { LinearProgressIndicator(progress = { state.progress }, Modifier.fillMaxWidth()) },
                confirmButton = {},
            )
        is UpdateState.Ready ->
            AlertDialog(
                onDismissRequest = viewModel::close,
                title = { Text(stringResource(R.string.update_ready_title, state.update.versionName)) },
                text = { Text(stringResource(R.string.update_verified)) },
                confirmButton = {
                    TextButton(onClick = { viewModel.install(state) }) { Text(stringResource(R.string.update_install)) }
                },
                dismissButton = {
                    TextButton(
                        onClick = viewModel::close,
                    ) { Text(stringResource(R.string.update_later)) }
                },
            )
        is UpdateState.Failed ->
            // Only what went wrong after the user chose to update; check failures stay quiet.
            if (state.reason != UpdateState.Reason.Network) {
                AlertDialog(
                    onDismissRequest = viewModel::close,
                    title = { Text(stringResource(R.string.update_failed)) },
                    text = {
                        Text(
                            stringResource(
                                if (state.reason ==
                                    UpdateState.Reason.Checksum
                                ) {
                                    R.string.update_checksum_failed
                                } else {
                                    R.string.update_install_failed
                                },
                            ),
                        )
                    },
                    confirmButton = {
                        TextButton(
                            onClick = viewModel::close,
                        ) { Text(stringResource(R.string.action_ok)) }
                    },
                )
            }
        else -> Unit
    }
}

/** Explains once why Android must allow Questhold to install apps, then opens that setting. */
@Composable
private fun PermissionDialog(onDone: () -> Unit) {
    val context = LocalContext.current
    AlertDialog(
        onDismissRequest = onDone,
        title = { Text(stringResource(R.string.update_permission_title)) },
        text = { Text(stringResource(R.string.update_permission_text)) },
        confirmButton = {
            TextButton(onClick = {
                onDone()
                context.startActivity(
                    Intent(Settings.ACTION_MANAGE_UNKNOWN_APP_SOURCES, ("package:" + context.packageName).toUri()),
                )
            }) { Text(stringResource(R.string.update_permission_open)) }
        },
        dismissButton = { TextButton(onClick = onDone) { Text(stringResource(R.string.update_later)) } },
    )
}

@Composable
private fun CompatDialog(
    appTooOld: Boolean,
    onDismiss: () -> Unit,
) {
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(if (appTooOld) R.string.compat_app_title else R.string.compat_server_title)) },
        text = { Text(stringResource(if (appTooOld) R.string.compat_app_text else R.string.compat_server_text)) },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_ok)) } },
    )
}

/** App updates in the profile: automatic check, channel, Wi-Fi only, download, check now. */
@Composable
fun UpdateSection(viewModel: UpdateViewModel = hiltViewModel()) {
    if (!viewModel.enabled) return
    val state by viewModel.state.collectAsStateWithLifecycle()
    val prefs = viewModel.prefs
    // The preferences are plain SharedPreferences: a counter redraws the section after a change.
    var revision by remember { mutableIntStateOf(0) }

    fun change(block: () -> Unit) {
        block()
        revision++
        viewModel.settingsChanged()
    }
    key(revision) {
        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(stringResource(R.string.update_settings), style = MaterialTheme.typography.titleMedium)
            Text(
                stringResource(R.string.update_version, BuildConfig.VERSION_NAME),
                style = MaterialTheme.typography.bodySmall,
            )
            SwitchRow(R.string.update_auto_check, prefs.autoCheck) { change { prefs.autoCheck = it } }
            Column(Modifier.selectableGroup()) {
                UpdateChannel.entries.forEach { channel ->
                    Row(
                        Modifier
                            .fillMaxWidth()
                            .selectable(
                                selected = prefs.channel == channel,
                                role = Role.RadioButton,
                                onClick = { change { prefs.channel = channel } },
                            ),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        RadioButton(selected = prefs.channel == channel, onClick = null)
                        Text(
                            stringResource(
                                if (channel ==
                                    UpdateChannel.Stable
                                ) {
                                    R.string.update_channel_stable
                                } else {
                                    R.string.update_channel_nightly
                                },
                            ),
                        )
                    }
                }
            }
            SwitchRow(R.string.update_wifi_only, prefs.wifiOnly) { change { prefs.wifiOnly = it } }
            SwitchRow(R.string.update_auto_download, prefs.autoDownload) { change { prefs.autoDownload = it } }
            OutlinedButton(onClick = viewModel::checkNow, enabled = state != UpdateState.Checking) {
                Text(stringResource(R.string.update_check_now))
            }
            val status =
                when (state) {
                    UpdateState.Checking -> R.string.update_checking
                    UpdateState.UpToDate -> R.string.update_up_to_date
                    is UpdateState.Failed -> R.string.update_check_failed
                    else -> null
                }
            status?.let { Text(stringResource(it), style = MaterialTheme.typography.bodySmall) }
        }
    }
}

@Composable
private fun SwitchRow(
    label: Int,
    checked: Boolean,
    onChange: (Boolean) -> Unit,
) {
    Row(
        Modifier
            .fillMaxWidth()
            .toggleable(value = checked, role = Role.Switch, onValueChange = onChange),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(stringResource(label), Modifier.weight(1f))
        Switch(checked = checked, onCheckedChange = null)
    }
}
