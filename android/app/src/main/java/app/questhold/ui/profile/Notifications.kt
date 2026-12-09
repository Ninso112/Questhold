// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import android.Manifest
import android.content.Context
import android.content.Intent
import android.os.Build
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.core.net.toUri
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LifecycleEventEffect
import app.questhold.R
import app.questhold.data.NotificationSettings
import app.questhold.notify.canNotify
import app.questhold.ui.LocalFeatures

/** Settings key on the server and the label of each notification type. */
private val TYPES =
    listOf(
        "quest_assigned" to R.string.channel_quest_assigned,
        "quest_completed" to R.string.channel_quest_completed,
        "level_up" to R.string.channel_level_up,
        "chronicle" to R.string.channel_chronicle,
        "reminders" to R.string.channel_reminders,
        "party" to R.string.channel_party,
    )

private fun NotificationSettings.get(key: String) =
    when (key) {
        "quest_assigned" -> questAssigned
        "quest_completed" -> questCompleted
        "level_up" -> levelUp
        "chronicle" -> chronicle
        "party" -> party
        else -> reminders
    }

/** Re-reads system state (permissions) whenever the screen comes back from the settings. */
@Composable
private fun <T> onResume(read: () -> T): T {
    var tick by remember { mutableIntStateOf(0) }
    LifecycleEventEffect(Lifecycle.Event.ON_RESUME) { tick++ }
    return remember(tick) { read() }
}

@Composable
fun NotificationSection(
    settings: NotificationSettings,
    pushActive: Boolean,
    exactAllowed: () -> Boolean,
    busy: Boolean,
    onChange: (String, Boolean) -> Unit,
) {
    val context = LocalContext.current
    val allowed = onResume { canNotify(context) }
    val exact = onResume(exactAllowed)
    Text(stringResource(R.string.notify_settings), style = MaterialTheme.typography.titleMedium)
    Text(
        stringResource(if (pushActive) R.string.notify_push_active else R.string.notify_polling),
        style = MaterialTheme.typography.bodySmall,
    )
    if (!allowed) NotificationPermissionCard(onDismiss = null)
    val features = LocalFeatures.current
    // What a party without these systems is never told about.
    val shown =
        TYPES.filter { (key, _) ->
            when (key) {
                "chronicle" -> features.chronicle
                "party" -> with(features) { gold || boss || swaps || duels || adventure }
                else -> true
            }
        }
    shown.forEach { (key, label) ->
        val checked = settings.get(key)
        Row(
            Modifier
                .fillMaxWidth()
                .toggleable(
                    value = checked,
                    enabled = !busy,
                    role = Role.Switch,
                    onValueChange = { onChange(key, it) },
                ),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(stringResource(label), Modifier.weight(1f))
            Switch(checked = checked, onCheckedChange = null, enabled = !busy)
        }
    }
    if (settings.reminders && !exact && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
        Text(stringResource(R.string.notify_exact_hint), style = MaterialTheme.typography.bodySmall)
        OutlinedButton(onClick = {
            context.startActivity(
                Intent(Settings.ACTION_REQUEST_SCHEDULE_EXACT_ALARM, ("package:" + context.packageName).toUri()),
            )
        }) { Text(stringResource(R.string.notify_exact_allow)) }
    }
    TextButton(onClick = { openChannelSettings(context) }) { Text(stringResource(R.string.notify_system_settings)) }
}

private fun openChannelSettings(context: Context) {
    context.startActivity(
        Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName),
    )
}

/**
 * Explains why the app wants to notify before Android asks. Without the runtime permission
 * (Android 12 and older, or a later refusal) it leads to the system settings instead.
 */
@Composable
fun NotificationPermissionCard(onDismiss: (() -> Unit)?) {
    val context = LocalContext.current
    var asked by remember { mutableStateOf(false) }
    val launcher = rememberLauncherForActivityResult(ActivityResultContracts.RequestPermission()) { asked = true }
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
        Column(Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.notify_permission_title), style = MaterialTheme.typography.titleMedium)
            Text(stringResource(R.string.notify_permission_text))
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = {
                    if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU && !asked) {
                        launcher.launch(Manifest.permission.POST_NOTIFICATIONS)
                    } else {
                        openChannelSettings(context)
                    }
                }) { Text(stringResource(R.string.notify_permission_allow)) }
                onDismiss?.let { TextButton(onClick = it) { Text(stringResource(R.string.notify_permission_later)) } }
            }
        }
    }
}
