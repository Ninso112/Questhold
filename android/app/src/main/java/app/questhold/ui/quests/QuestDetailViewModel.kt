// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import android.content.Context
import android.graphics.BitmapFactory
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.setValue
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.asImageBitmap
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Bonus
import app.questhold.data.CompleteResult
import app.questhold.data.GameRepository
import app.questhold.data.Me
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestItem
import app.questhold.data.QuestRepository
import app.questhold.data.StepCheck
import app.questhold.ui.UiError
import app.questhold.ui.error
import app.questhold.ui.hero.squareJpeg
import dagger.hilt.android.lifecycle.HiltViewModel
import dagger.hilt.android.qualifiers.ApplicationContext
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.MediaType.Companion.toMediaType
import okhttp3.RequestBody.Companion.toRequestBody
import javax.inject.Inject

/** What the player earned, shown as the completion celebration. */
data class Reward(
    val xp: Int,
    val gold: Int,
    /** New level and title key on a level-up. */
    val levelUp: Pair<Int, String>?,
    /** Completed offline: XP is the quest's reward, confirmed once sent. */
    val queued: Boolean,
    val bonuses: List<Bonus> = emptyList(),
)

data class QuestActionState(
    val busy: Boolean = false,
    val error: UiError? = null,
    val reward: Reward? = null,
    val deleted: Boolean = false,
)

@HiltViewModel
class QuestDetailViewModel
    @Inject
    constructor(
        private val quests: QuestRepository,
        private val party: PartyRepository,
        private val game: GameRepository,
        @param:ApplicationContext private val context: Context,
    ) : ViewModel() {
        private var id: String = ""
        private val mutableActions = MutableStateFlow(QuestActionState())
        val actions = mutableActions.asStateFlow()
        val members = party.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val item = MutableStateFlow<QuestItem?>(null)
        val quest = item.asStateFlow()
        private val mutablePhoto = MutableStateFlow<ImageBitmap?>(null)
        val photo = mutablePhoto.asStateFlow()

        /** The proof photo; called again when it is replaced. */
        fun loadPhoto() {
            viewModelScope.launch {
                val bytes = (game.questPhoto(id) as? Outcome.Ok)?.value ?: return@launch
                mutablePhoto.value =
                    withContext(Dispatchers.Default) {
                        BitmapFactory.decodeByteArray(bytes, 0, bytes.size)?.asImageBitmap()
                    }
            }
        }

        fun load(questId: String) {
            if (questId == id && item.value != null) return
            id = questId
            viewModelScope.launch { quests.quest(questId).collect { item.value = it } }
        }

        fun complete(
            quest: Quest,
            me: Me,
            helperIds: List<String>,
        ) = act {
            when (val result = quests.complete(quest, me.userId, helperIds)) {
                is CompleteResult.Done -> {
                    val award = result.completion.awards.firstOrNull { it.userId == me.userId }
                    val title = (party.refreshMe() as? Outcome.Ok)?.value?.titleKey ?: me.titleKey
                    val levelUp = award?.takeIf { it.levelAfter > it.levelBefore }?.let { it.levelAfter to title }
                    mutableActions.update {
                        it.copy(
                            reward =
                                Reward(
                                    award?.amount ?: 0,
                                    award?.gold ?: 0,
                                    levelUp,
                                    queued = false,
                                    bonuses = result.completion.bonuses,
                                ),
                        )
                    }
                    null
                }
                CompleteResult.Queued -> {
                    mutableActions.update { it.copy(reward = Reward(quest.xpAward, 0, null, queued = true)) }
                    null
                }
                is CompleteResult.Failed -> result.outcome.error()
            }
        }

        /** Gold on the quest; 0 withdraws the player's own stake. */
        fun bounty(amount: Int) = act { game.bounty(id, amount).error() }

        fun setAccepted(accepted: Boolean) = act { quests.setAccepted(id, accepted).error() }

        fun delete() =
            act {
                val result = quests.delete(id)
                if (result is Outcome.Ok) mutableActions.update { it.copy(deleted = true) }
                result.error()
            }

        fun checkStep(
            step: String,
            done: Boolean,
        ) = act { quests.change { it.checkStep(id, step, StepCheck(done)) }.error() }

        /** The proof photo, as a square JPEG like a hero picture; encoded off the main thread. */
        fun uploadPhoto(uri: Uri) =
            act {
                val jpeg =
                    withContext(Dispatchers.Default) { squareJpeg(context.contentResolver, uri) }
                        ?: return@act UiError.Res(R.string.hero_picture_unreadable)
                quests.change { it.putQuestPhoto(id, jpeg.toRequestBody("image/jpeg".toMediaType())) }.error()
            }

        fun dismissReward() = mutableActions.update { it.copy(reward = null) }

        private fun act(block: suspend () -> UiError?) {
            if (actions.value.busy) return
            mutableActions.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val error = block()
                mutableActions.update { it.copy(busy = false, error = error) }
            }
        }
    }
