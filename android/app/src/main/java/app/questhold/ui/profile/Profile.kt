// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Card
import androidx.compose.material3.FilterChip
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
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.ChronicleSettings
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.notify.Notifier
import app.questhold.notify.PushRegistration
import app.questhold.notify.Reminders
import app.questhold.ui.AVATARS
import app.questhold.ui.Avatar
import app.questhold.ui.ErrorText
import app.questhold.ui.LanguageMenu
import app.questhold.ui.LevelProgress
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.update.UpdateSection
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import javax.inject.Inject

const val MAX_DISPLAY_NAME = 40
private const val TIME_LENGTH = 5 // "HH:MM"
private val TIME = Regex("([01]\\d|2[0-3]):[0-5]\\d")

data class ProfileStatus(
    val busy: Boolean = false,
    val error: UiError? = null,
    val invite: String? = null,
)

@HiltViewModel
class ProfileViewModel
    @Inject
    constructor(
        private val repository: PartyRepository,
        private val auth: AuthRepository,
        push: PushRegistration,
        private val reminders: Reminders,
        private val notifier: Notifier,
    ) : ViewModel() {
        val pushActive = push.active.stateIn(viewModelScope, SharingStarted.Eagerly, false)

        fun exactAllowed() = reminders.exactAllowed()

        /** Reminders are scheduled on the device: apply a change right away. */
        fun setNotification(
            key: String,
            on: Boolean,
        ) = run {
            val result =
                repository.updateMe(
                    JsonObject(
                        mapOf(
                            "notifications" to JsonObject(mapOf(key to JsonPrimitive(on))),
                        ),
                    ),
                )
            if (result is Outcome.Ok && key == "reminders") notifier.check(post = false)
            result
        }

        val me = repository.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val party = repository.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableStatus = MutableStateFlow(ProfileStatus())
        val status = mutableStatus.asStateFlow()

        fun setAvatar(icon: String?) =
            run {
                repository.updateMe(
                    JsonObject(
                        mapOf(
                            "avatar_icon" to (icon?.let(::JsonPrimitive) ?: JsonNull),
                        ),
                    ),
                )
            }

        fun setDisplayName(name: String) {
            val trimmed = name.trim()
            if (trimmed.isEmpty() || trimmed.length > MAX_DISPLAY_NAME) {
                mutableStatus.update { it.copy(error = UiError.Res(R.string.profile_name_invalid)) }
                return
            }
            run { repository.updateMe(JsonObject(mapOf("display_name" to JsonPrimitive(trimmed)))) }
        }

        fun createInvite() =
            run {
                val result = repository.createInvite()
                if (result is Outcome.Ok) mutableStatus.update { it.copy(invite = result.value.code) }
                result
            }

        fun setChronicle(settings: ChronicleSettings) {
            if (!TIME.matches(settings.time)) {
                mutableStatus.update { it.copy(error = UiError.Res(R.string.chronicle_time_invalid)) }
                return
            }
            run { repository.updateChronicle(settings) }
        }

        fun signOut() {
            viewModelScope.launch { auth.logout() }
        }

        private fun run(call: suspend () -> Outcome<*>) {
            if (status.value.busy) return
            mutableStatus.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call()
                mutableStatus.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

@Composable
fun ProfileTab(
    openStyle: () -> Unit,
    viewModel: ProfileViewModel = hiltViewModel(),
) {
    val me by viewModel.me.collectAsStateWithLifecycle()
    val party by viewModel.party.collectAsStateWithLifecycle()
    val status by viewModel.status.collectAsStateWithLifecycle()
    val character = me ?: return
    val admin = character.partyRole == "admin"
    Column(
        Modifier
            .fillMaxSize()
            .verticalScroll(rememberScrollState())
            .padding(24.dp)
            .widthIn(max = 640.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Avatar(character, size = 72.dp)
            Column(Modifier.weight(1f)) {
                Text(character.displayName, style = MaterialTheme.typography.headlineSmall)
                Text("@" + character.username, style = MaterialTheme.typography.bodyMedium)
            }
            LanguageMenu()
        }
        LevelProgress(character)
        ErrorText(status.error)
        NameField(character.displayName, viewModel::setDisplayName)
        Text(stringResource(R.string.profile_avatar), style = MaterialTheme.typography.titleSmall)
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            FilterChip(
                selected = character.avatarIcon == null,
                onClick = { viewModel.setAvatar(null) },
                label = { Text(stringResource(R.string.profile_avatar_initials)) },
            )
            AVATARS.forEach { (key, emoji) ->
                FilterChip(
                    selected = character.avatarIcon == key,
                    onClick = { viewModel.setAvatar(key) },
                    label = { Text(emoji) },
                    modifier = Modifier.semantics { contentDescription = key },
                )
            }
        }
        HorizontalDivider()
        party?.let { current ->
            Text(current.name, style = MaterialTheme.typography.titleLarge)
            current.members.forEach { member ->
                Card(Modifier.fillMaxWidth()) {
                    Row(
                        Modifier.padding(12.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Avatar(member)
                        Column(Modifier.weight(1f)) {
                            Text(member.displayName, style = MaterialTheme.typography.titleMedium)
                            LevelProgress(member)
                        }
                    }
                }
            }
            OutlinedButton(onClick = viewModel::createInvite, enabled = !status.busy) {
                Text(stringResource(R.string.party_invite))
            }
            status.invite?.let { code ->
                SelectionContainer {
                    Text(stringResource(R.string.party_invite_code, code), style = MaterialTheme.typography.titleMedium)
                }
            }
            if (admin) {
                HorizontalDivider()
                ChronicleSettingsForm(current.chronicle, status.busy, viewModel::setChronicle)
                OutlinedButton(onClick = openStyle) { Text(stringResource(R.string.style_title)) }
            }
        }
        HorizontalDivider()
        val pushActive by viewModel.pushActive.collectAsStateWithLifecycle()
        NotificationSection(
            settings = character.notifications,
            pushActive = pushActive,
            exactAllowed = viewModel::exactAllowed,
            busy = status.busy,
            onChange = viewModel::setNotification,
        )
        HorizontalDivider()
        UpdateSection()
        HorizontalDivider()
        TextButton(onClick = viewModel::signOut) { Text(stringResource(R.string.home_sign_out)) }
    }
}

@Composable
private fun NameField(
    current: String,
    onSave: (String) -> Unit,
) {
    var name by remember(current) { mutableStateOf(current) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = name,
            onValueChange = { name = it },
            label = { Text(stringResource(R.string.register_display_name)) },
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        if (name != current) TextButton(onClick = { onSave(name) }) { Text(stringResource(R.string.action_save)) }
    }
}

@Composable
private fun ChronicleSettingsForm(
    settings: ChronicleSettings,
    busy: Boolean,
    onSave: (ChronicleSettings) -> Unit,
) {
    var time by remember(settings) { mutableStateOf(settings.time) }
    Text(stringResource(R.string.chronicle_settings), style = MaterialTheme.typography.titleMedium)
    OutlinedTextField(
        value = time,
        onValueChange = { time = it.take(TIME_LENGTH) },
        label = { Text(stringResource(R.string.chronicle_time)) },
        supportingText = { Text(stringResource(R.string.chronicle_time_hint)) },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        listOf(
            "encourage" to R.string.chronicle_when_empty_encourage,
            "skip" to R.string.chronicle_when_empty_skip,
        ).forEach { (value, label) ->
            FilterChip(
                selected = settings.whenEmpty == value,
                onClick = { onSave(ChronicleSettings(time, value)) },
                label = { Text(stringResource(label)) },
                enabled = !busy,
            )
        }
    }
    if (time != settings.time) {
        TextButton(onClick = { onSave(ChronicleSettings(time, settings.whenEmpty)) }, enabled = !busy) {
            Text(stringResource(R.string.action_save))
        }
    }
}
