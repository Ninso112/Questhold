// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.questhold.data.Api
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.QuestRepository
import app.questhold.data.Room
import app.questhold.data.StylePreset
import app.questhold.data.TemplateInput
import app.questhold.data.outcome
import app.questhold.ui.UiError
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
import javax.inject.Inject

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
