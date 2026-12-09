// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material3.DatePicker
import androidx.compose.material3.DatePickerDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TimePicker
import androidx.compose.material3.rememberDatePickerState
import androidx.compose.material3.rememberTimePickerState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.text.input.KeyboardType
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Member
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestDraft
import app.questhold.data.QuestRepository
import app.questhold.data.RecurrenceInput
import app.questhold.data.Room
import app.questhold.data.StylePreset
import app.questhold.data.TemplateInput
import app.questhold.data.TimeWindow
import app.questhold.data.outcome
import app.questhold.ui.BusyButton
import app.questhold.ui.DIFFICULTIES
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.appLocale
import app.questhold.ui.difficultyName
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import java.time.DayOfWeek
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.ZoneOffset
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.time.format.TextStyle
import javax.inject.Inject

const val MAX_TITLE = 120
const val MAX_DESCRIPTION = 1000
const val MAX_STEPS = 20

/** A time window being edited: shown from [start] to [end] on [days]. */
data class QuestWindow(
    val start: LocalTime = LocalTime.of(DEFAULT_WINDOW_START, 0),
    val end: LocalTime = LocalTime.of(DEFAULT_WINDOW_END, 0),
    val days: Set<DayOfWeek> = DayOfWeek.entries.toSet(),
) {
    fun toWindow() = TimeWindow(start.toString(), end.toString(), days.map { it.value }.sorted())

    companion object {
        fun of(window: TimeWindow) =
            QuestWindow(
                LocalTime.parse(window.start),
                LocalTime.parse(window.end),
                window.days.map(DayOfWeek::of).toSet(),
            )
    }
}

private const val DEFAULT_WINDOW_START = 6
private const val DEFAULT_WINDOW_END = 12

/** What a new quest starts from: a template or a maintenance task. */
@Serializable
data class Prefill(
    val title: String,
    val description: String? = null,
    val difficulty: String = "medium",
    val roomId: String? = null,
    val steps: List<String> = emptyList(),
    val rrule: String? = null,
)

data class QuestForm(
    val title: String = "",
    val description: String = "",
    val difficulty: String = "medium",
    val assigneeId: String? = null,
    val dueDate: LocalDate? = null,
    val dueTime: LocalTime? = null,
    val repeat: RepeatRule? = null,
    /** A story style of its own (unlocked by level); null follows the party's. */
    val stylePreset: String? = null,
    val roomId: String? = null,
    val blockedBy: String? = null,
    val window: QuestWindow? = null,
    val steps: List<String> = emptyList(),
    /** A step is checked: the steps stay as they are. */
    val stepsLocked: Boolean = false,
) {
    /** The first problem with the form, or null when it can be sent. */
    fun validate(): Int? =
        when {
            title.isBlank() || title.trim().length > MAX_TITLE -> R.string.quest_title_invalid
            description.trim().length > MAX_DESCRIPTION -> R.string.quest_description_too_long
            repeat != null && dueDate == null -> R.string.quest_repeat_needs_date
            repeat != null && repeat.interval !in 1..RepeatRule.MAX_INTERVAL -> R.string.quest_interval_invalid
            !stepsValid() -> R.string.quest_steps_invalid
            window != null && (window.days.isEmpty() || window.start == window.end) -> R.string.quest_window_invalid
            else -> null
        }

    private fun stepsValid() = steps.size <= MAX_STEPS && steps.all { it.isNotBlank() && it.trim().length <= MAX_TITLE }

    fun toDraft() =
        QuestDraft(
            title = title.trim(),
            description = description.trim().ifEmpty { null },
            difficulty = difficulty,
            assigneeId = assigneeId,
            dueDate = dueDate?.toString(),
            dueTime = dueTime?.takeIf { dueDate != null }?.toString(),
            recurrence = repeat?.let { RecurrenceInput(it.toRrule()) },
            stylePreset = stylePreset,
            roomId = roomId,
            blockedBy = blockedBy,
            window = window?.toWindow(),
            steps = if (stepsLocked) null else steps.map(String::trim),
        )

    companion object {
        fun of(quest: Quest) =
            QuestForm(
                title = quest.title,
                description = quest.description.orEmpty(),
                difficulty = quest.difficulty,
                assigneeId = quest.assigneeId,
                dueDate = quest.dueDate?.let(LocalDate::parse),
                dueTime = quest.dueTime?.let(LocalTime::parse),
                repeat = quest.recurrence?.let { RepeatRule.parse(it.rrule) },
                stylePreset = quest.stylePreset,
                roomId = quest.roomId,
                blockedBy = quest.blockedBy,
                window = quest.window?.let(QuestWindow::of),
                steps = quest.steps.map { it.title },
                stepsLocked = quest.steps.any { it.doneAt != null },
            )

        fun of(prefill: Prefill) =
            QuestForm(
                title = prefill.title,
                description = prefill.description.orEmpty(),
                difficulty = prefill.difficulty,
                roomId = prefill.roomId,
                steps = prefill.steps,
                repeat = prefill.rrule?.let(RepeatRule::parse),
                dueDate = prefill.rrule?.let { LocalDate.now() },
            )
    }
}

data class EditQuestState(
    val form: QuestForm = QuestForm(),
    val loaded: Boolean = false,
    val busy: Boolean = false,
    val error: UiError? = null,
    val saved: Boolean = false,
)

@HiltViewModel
class EditQuestViewModel
    @Inject
    constructor(
        private val quests: QuestRepository,
        private val api: Api,
        private val repository: PartyRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(EditQuestState())
        val state = mutableState.asStateFlow()
        val rooms = MutableStateFlow<List<Room>>(emptyList())

        /** Open quests this one may wait for. */
        val openQuests =
            quests.open
                .map { list -> list.map { it.quest }.filter { it.id != id } }
                .stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
        private val mutableTemplateSaved = MutableStateFlow(false)
        val templateSaved = mutableTemplateSaved.asStateFlow()
        val party = repository.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutablePresets = MutableStateFlow<List<StylePreset>>(emptyList())

        /** Story styles to pick from, once the player's level unlocks them. */
        val presets = mutablePresets.asStateFlow()

        init {
            viewModelScope.launch {
                val level = repository.me.first()?.level ?: return@launch
                val unlocked =
                    repository.meta
                        .first()
                        ?.unlocks
                        ?.questStyleLevel ?: return@launch
                if (level < unlocked) return@launch
                (outcome { api.stylePresets().items } as? Outcome.Ok)?.let { mutablePresets.value = it.value }
            }
            viewModelScope.launch {
                (outcome { api.rooms().items } as? Outcome.Ok)?.let { rooms.value = it.value }
            }
        }

        private var id: String? = null

        fun load(
            questId: String?,
            prefill: Prefill?,
        ) {
            if (state.value.loaded) return
            id = questId
            if (questId == null) {
                mutableState.update { it.copy(form = prefill?.let(QuestForm::of) ?: it.form, loaded = true) }
                return
            }
            viewModelScope.launch {
                val quest = quests.quest(questId).first()?.quest
                mutableState.update { it.copy(form = quest?.let(QuestForm::of) ?: it.form, loaded = true) }
            }
        }

        /** Keeps the form as a template of the party. */
        fun saveTemplate() {
            val form = state.value.form
            form.validate()?.let { problem ->
                mutableState.update { it.copy(error = UiError.Res(problem)) }
                return
            }
            viewModelScope.launch {
                val input =
                    TemplateInput(
                        form.title.trim(),
                        form.description.trim().ifEmpty { null },
                        form.difficulty,
                        form.roomId,
                        form.steps.map(String::trim),
                    )
                val result = outcome { api.createTemplate(input) }
                mutableTemplateSaved.value = result is Outcome.Ok
                mutableState.update { it.copy(error = result.error()) }
            }
        }

        fun edit(change: (QuestForm) -> QuestForm) =
            mutableState.update { it.copy(form = change(it.form), error = null) }

        fun save() {
            val current = state.value
            if (current.busy) return
            current.form.validate()?.let { problem ->
                mutableState.update { it.copy(error = UiError.Res(problem)) }
                return
            }
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = quests.save(id, current.form.toDraft())
                mutableState.update { it.copy(busy = false, error = result.error(), saved = result is Outcome.Ok) }
            }
        }
    }

@Composable
fun EditQuestScreen(
    id: String?,
    onDone: () -> Unit,
    prefill: Prefill? = null,
    viewModel: EditQuestViewModel = hiltViewModel(),
) {
    LaunchedEffect(id) { viewModel.load(id, prefill) }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val party by viewModel.party.collectAsStateWithLifecycle()
    val presets by viewModel.presets.collectAsStateWithLifecycle()
    val rooms by viewModel.rooms.collectAsStateWithLifecycle()
    val openQuests by viewModel.openQuests.collectAsStateWithLifecycle()
    val templateSaved by viewModel.templateSaved.collectAsStateWithLifecycle()
    LaunchedEffect(state.saved) { if (state.saved) onDone() }
    SubScreen(
        title = stringResource(if (id == null) R.string.quest_new else R.string.quest_edit),
        onBack = onDone,
    ) {
        if (!state.loaded) return@SubScreen
        QuestFormFields(state.form, party?.members.orEmpty(), viewModel::edit)
        if (presets.isNotEmpty()) StyleField(state.form.stylePreset, presets, viewModel::edit)
        HouseholdFields(state.form, rooms, openQuests, viewModel::edit)
        ErrorText(state.error)
        BusyButton(stringResource(R.string.action_save), state.busy, viewModel::save)
        if (templateSaved) {
            Text(stringResource(R.string.template_saved), color = MaterialTheme.colorScheme.primary)
        } else {
            TextButton(onClick = viewModel::saveTemplate) { Text(stringResource(R.string.template_save)) }
        }
    }
}

@Composable
private fun QuestFormFields(
    form: QuestForm,
    members: List<Member>,
    edit: ((QuestForm) -> QuestForm) -> Unit,
) {
    OutlinedTextField(
        value = form.title,
        onValueChange = { value -> edit { it.copy(title = value) } },
        label = { Text(stringResource(R.string.quest_title)) },
        supportingText = { Text("${form.title.length} / $MAX_TITLE") },
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    OutlinedTextField(
        value = form.description,
        onValueChange = { value -> edit { it.copy(description = value) } },
        label = { Text(stringResource(R.string.quest_description)) },
        minLines = 2,
        modifier = Modifier.fillMaxWidth(),
    )
    Text(stringResource(R.string.quest_difficulty), style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        DIFFICULTIES.forEach { difficulty ->
            FilterChip(
                selected = form.difficulty == difficulty,
                onClick = { edit { it.copy(difficulty = difficulty) } },
                label = { Text(stringResource(difficultyName(difficulty))) },
            )
        }
    }
    AssigneeField(form.assigneeId, members) { value -> edit { it.copy(assigneeId = value) } }
    DueFields(form, edit)
    RepeatFields(form.repeat) { value -> edit { it.copy(repeat = value) } }
}

@Composable
private fun AssigneeField(
    assigneeId: String?,
    members: List<Member>,
    onChange: (String?) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val everyone = stringResource(R.string.quest_everyone)
    val name = members.firstOrNull { it.userId == assigneeId }?.displayName ?: everyone
    Text(stringResource(R.string.quest_assignee_label), style = MaterialTheme.typography.titleSmall)
    Box {
        OutlinedButton(onClick = { open = true }) { Text(name) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            (listOf(null to everyone) + members.map { it.userId to it.displayName }).forEach { (id, label) ->
                DropdownMenuItem(text = { Text(label) }, onClick = {
                    onChange(id)
                    open = false
                })
            }
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun DueFields(
    form: QuestForm,
    edit: ((QuestForm) -> QuestForm) -> Unit,
) {
    var pickDate by remember { mutableStateOf(false) }
    var pickTime by remember { mutableStateOf(false) }
    val locale = appLocale()
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedButton(onClick = { pickDate = true }) {
            Text(
                form.dueDate?.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale))
                    ?: stringResource(R.string.quest_due_date),
            )
        }
        if (form.dueDate != null) {
            OutlinedButton(onClick = { pickTime = true }) {
                Text(
                    form.dueTime?.format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))
                        ?: stringResource(R.string.quest_due_time),
                )
            }
            TextButton(onClick = { edit { it.copy(dueDate = null, dueTime = null) } }) {
                Text(stringResource(R.string.quest_due_clear))
            }
        }
    }
    if (pickDate) {
        val initial = (form.dueDate ?: LocalDate.now()).atStartOfDay().toInstant(ZoneOffset.UTC).toEpochMilli()
        val picker = rememberDatePickerState(initialSelectedDateMillis = initial)
        DatePickerDialog(
            onDismissRequest = { pickDate = false },
            confirmButton = {
                TextButton(onClick = {
                    picker.selectedDateMillis?.let { millis ->
                        val date = Instant.ofEpochMilli(millis).atOffset(ZoneOffset.UTC).toLocalDate()
                        edit { it.copy(dueDate = date) }
                    }
                    pickDate = false
                }) { Text(stringResource(R.string.action_ok)) }
            },
            dismissButton = {
                TextButton(
                    onClick = { pickDate = false },
                ) { Text(stringResource(R.string.action_cancel)) }
            },
        ) { DatePicker(picker) }
    }
    if (pickTime) {
        val initial = form.dueTime ?: LocalTime.of(DEFAULT_HOUR, 0)
        val picker = rememberTimePickerState(initial.hour, initial.minute)
        androidx.compose.material3.AlertDialog(
            onDismissRequest = { pickTime = false },
            confirmButton = {
                TextButton(onClick = {
                    edit { it.copy(dueTime = LocalTime.of(picker.hour, picker.minute)) }
                    pickTime = false
                }) { Text(stringResource(R.string.action_ok)) }
            },
            dismissButton = {
                TextButton(onClick = {
                    edit { it.copy(dueTime = null) }
                    pickTime = false
                }) { Text(stringResource(R.string.quest_due_clear)) }
            },
            text = { TimePicker(picker) },
        )
    }
}

private const val DEFAULT_HOUR = 18

@Composable
private fun RepeatFields(
    repeat: RepeatRule?,
    onChange: (RepeatRule?) -> Unit,
) {
    Text(stringResource(R.string.quest_repeat), style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(selected = repeat == null, onClick = {
            onChange(null)
        }, label = { Text(stringResource(R.string.repeat_never)) })
        listOf(
            Freq.Daily to R.string.repeat_daily,
            Freq.Weekly to R.string.repeat_weekly,
            Freq.Monthly to R.string.repeat_monthly,
        ).forEach { (freq, label) ->
            FilterChip(
                selected = repeat?.freq == freq,
                onClick = { onChange(RepeatRule(freq, repeat?.interval ?: 1, repeat?.days.orEmpty())) },
                label = { Text(stringResource(label)) },
            )
        }
    }
    if (repeat == null) return
    var interval by remember(repeat.freq) { mutableStateOf(repeat.interval.toString()) }
    OutlinedTextField(
        value = interval,
        onValueChange = { value ->
            interval = value.filter(Char::isDigit).take(RepeatRule.MAX_INTERVAL.toString().length)
            onChange(repeat.copy(interval = interval.toIntOrNull() ?: 0))
        },
        label = { Text(stringResource(R.string.repeat_interval)) },
        supportingText = { Text(describeRule(repeat.toRrule())) },
        keyboardOptions = KeyboardOptions(keyboardType = KeyboardType.Number),
        singleLine = true,
        modifier = Modifier.fillMaxWidth(),
    )
    if (repeat.freq == Freq.Weekly) {
        val locale = appLocale()
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            DayOfWeek.entries.forEach { day ->
                FilterChip(
                    selected = day in repeat.days,
                    onClick = {
                        onChange(
                            repeat.copy(
                                days =
                                    if (day in
                                        repeat.days
                                    ) {
                                        repeat.days - day
                                    } else {
                                        repeat.days + day
                                    },
                            ),
                        )
                    },
                    label = { Text(day.getDisplayName(TextStyle.SHORT, locale)) },
                )
            }
        }
    }
}

@Composable
private fun StyleField(
    selected: String?,
    presets: List<StylePreset>,
    edit: ((QuestForm) -> QuestForm) -> Unit,
) {
    var open by remember { mutableStateOf(false) }
    val party = stringResource(R.string.quest_style_party)
    Text(stringResource(R.string.quest_style), style = MaterialTheme.typography.titleSmall)
    Box {
        OutlinedButton(onClick = { open = true }) { Text(presets.firstOrNull { it.id == selected }?.name ?: party) }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            (listOf(null to party) + presets.map { it.id to it.name }).forEach { (id, label) ->
                DropdownMenuItem(text = { Text(label) }, onClick = {
                    edit { it.copy(stylePreset = id) }
                    open = false
                })
            }
        }
    }
}
