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
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.foundation.verticalScroll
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
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.navigation3.runtime.NavKey
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.AuthRepository
import app.questhold.data.ChronicleSettings
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Rest
import app.questhold.notify.Notifier
import app.questhold.notify.PushRegistration
import app.questhold.notify.Reminders
import app.questhold.ui.Avatar
import app.questhold.ui.ErrorText
import app.questhold.ui.LanguageMenu
import app.questhold.ui.LevelProgress
import app.questhold.ui.UiError
import app.questhold.ui.appLocale
import app.questhold.ui.error
import app.questhold.ui.fullName
import app.questhold.ui.hero.HeroEditSection
import app.questhold.ui.hero.PartyPlaySection
import app.questhold.ui.main.AccountKey
import app.questhold.ui.main.AdventureKey
import app.questhold.ui.main.BackupKey
import app.questhold.ui.main.FeaturesKey
import app.questhold.ui.main.HeroKey
import app.questhold.ui.main.LinkKey
import app.questhold.ui.main.PartyAdminKey
import app.questhold.ui.main.PerksKey
import app.questhold.ui.main.RewardsKey
import app.questhold.ui.main.ShopKey
import app.questhold.ui.main.StatsKey
import app.questhold.ui.main.StyleKey
import app.questhold.ui.main.SwapsKey
import app.questhold.update.UpdateSection
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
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
        private val api: Api,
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

        /** Rest days from today; none clears them. */
        fun setRest(days: Int?) =
            run {
                if (days == null) {
                    repository.storeMe { api.endRest() }
                } else {
                    val today = LocalDate.now()
                    repository.storeMe { api.setRest(Rest(today.toString(), today.plusDays(days - 1L).toString())) }
                }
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
    open: (NavKey) -> Unit,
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
                Text(character.fullName(), style = MaterialTheme.typography.headlineSmall)
                Text("@" + character.username, style = MaterialTheme.typography.bodyMedium)
            }
            LanguageMenu()
        }
        LevelProgress(character)
        ErrorText(status.error)
        NameField(character.displayName, viewModel::setDisplayName)
        HeroEditSection(character)
        RestSection(character.rest, status.busy, viewModel::setRest)
        HorizontalDivider()
        party?.let { current ->
            PartyPlaySection(
                party = current,
                openHero = { open(HeroKey(it)) },
                openShop = { open(ShopKey) },
                openRewards = { open(RewardsKey) },
                openSwaps = { open(SwapsKey) },
                openAdventure = { open(AdventureKey) },
                openPerks = { open(PerksKey) },
            )
            OutlinedButton(onClick = viewModel::createInvite, enabled = !status.busy) {
                Text(stringResource(R.string.party_invite))
            }
            status.invite?.let { code ->
                SelectionContainer {
                    Text(stringResource(R.string.party_invite_code, code), style = MaterialTheme.typography.titleMedium)
                }
            }
            if (admin && current.features.chronicle) {
                HorizontalDivider()
                ChronicleSettingsForm(current.chronicle, status.busy, viewModel::setChronicle)
                OutlinedButton(onClick = { open(StyleKey) }) { Text(stringResource(R.string.style_title)) }
            }
        }
        if (character.partyId != null) {
            HorizontalDivider()
            FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                OutlinedButton(onClick = { open(FeaturesKey) }) { Text(stringResource(R.string.features_title)) }
                if (admin) {
                    OutlinedButton(
                        onClick = { open(PartyAdminKey) },
                    ) { Text(stringResource(R.string.admin_title)) }
                }
                OutlinedButton(onClick = { open(StatsKey) }) { Text(stringResource(R.string.stats_title)) }
                OutlinedButton(onClick = { open(LinkKey) }) { Text(stringResource(R.string.link_title)) }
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
        if (character.serverAdmin) {
            HorizontalDivider()
            OutlinedButton(onClick = { open(BackupKey) }) { Text(stringResource(R.string.backup_title)) }
        }
        HorizontalDivider()
        UpdateSection()
        HorizontalDivider()
        OutlinedButton(onClick = { open(AccountKey) }) { Text(stringResource(R.string.account_title)) }
        TextButton(onClick = viewModel::signOut) { Text(stringResource(R.string.home_sign_out)) }
    }
}

const val MAX_REST_DAYS = 60

@Composable
private fun RestSection(
    rest: Rest?,
    busy: Boolean,
    onChange: (Int?) -> Unit,
) {
    Text(stringResource(R.string.rest_title), style = MaterialTheme.typography.titleSmall)
    if (rest != null) {
        val format = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(appLocale())
        Text(stringResource(R.string.rest_until, LocalDate.parse(rest.until).format(format)))
        OutlinedButton(onClick = { onChange(null) }, enabled = !busy) { Text(stringResource(R.string.rest_end)) }
        return
    }
    Text(stringResource(R.string.rest_hint), style = MaterialTheme.typography.bodySmall)
    var days by remember { mutableStateOf("3") }
    val count = days.toIntOrNull()?.takeIf { it in 1..MAX_REST_DAYS }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = days,
            onValueChange = { days = it.filter(Char::isDigit).take(2) },
            label = { Text(stringResource(R.string.rest_days)) },
            keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        OutlinedButton(onClick = { count?.let(onChange) }, enabled = !busy && count != null) {
            Text(stringResource(R.string.rest_start))
        }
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
