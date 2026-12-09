// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import android.content.Context
import android.net.Uri
import android.provider.Settings
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.spring
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.scale
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Bonus
import app.questhold.data.CompleteResult
import app.questhold.data.GameRepository
import app.questhold.data.Me
import app.questhold.data.Member
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.Quest
import app.questhold.data.QuestItem
import app.questhold.data.QuestRepository
import app.questhold.data.StepCheck
import app.questhold.ui.BusyButton
import app.questhold.ui.ErrorText
import app.questhold.ui.ReadAloud
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.adventure.eventName
import app.questhold.ui.difficultyName
import app.questhold.ui.error
import app.questhold.ui.formatDue
import app.questhold.ui.hero.squareJpeg
import app.questhold.ui.isOverdue
import app.questhold.ui.titleName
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

@Composable
fun QuestDetailScreen(
    id: String,
    me: Me,
    onBack: () -> Unit,
    onEdit: () -> Unit,
    viewModel: QuestDetailViewModel = hiltViewModel(),
) {
    LaunchedEffect(id) { viewModel.load(id) }
    val item by viewModel.quest.collectAsStateWithLifecycle()
    val actions by viewModel.actions.collectAsStateWithLifecycle()
    val party by viewModel.members.collectAsStateWithLifecycle()
    val members = party?.members.orEmpty()
    LaunchedEffect(actions.deleted) { if (actions.deleted) onBack() }
    val current = item
    SubScreen(
        title = stringResource(R.string.quest_detail_title),
        onBack = onBack,
        actions = {
            if (current?.quest?.isOpen == true && !current.pendingSync) {
                TextButton(onClick = onEdit) { Text(stringResource(R.string.action_edit)) }
            }
        },
    ) {
        if (current == null) return@SubScreen
        QuestBody(current, members)
        Steps(current.quest, me, members, actions.busy, viewModel::checkStep)
        if (current.quest.isOpen) PhotoProof(current.quest, actions.busy, viewModel::uploadPhoto)
        ErrorText(actions.error)
        if (current.quest.isOpen) {
            QuestActions(current.quest, me, members, actions.busy, viewModel)
        }
    }
    actions.reward?.let { Celebration(it, viewModel::dismissReward) }
}

@Composable
private fun QuestBody(
    item: QuestItem,
    members: List<Member>,
) {
    val quest = item.quest
    val names = members.associate { it.userId to it.displayName }
    Text(quest.displayTitle, style = MaterialTheme.typography.headlineMedium)
    if (quest.cursedAt != null) {
        Text(
            stringResource(R.string.quest_cursed),
            style = MaterialTheme.typography.titleSmall,
            color = MaterialTheme.colorScheme.error,
        )
    }
    Text(
        stringResource(R.string.quest_chore, quest.title),
        style = MaterialTheme.typography.titleMedium,
        color = MaterialTheme.colorScheme.onSurfaceVariant,
    )
    when {
        quest.story != null -> {
            Text(quest.story.text, style = MaterialTheme.typography.bodyLarge)
            ReadAloud(quest.story.text)
        }
        quest.storyStatus == "pending" -> Text(stringResource(R.string.quest_story_pending))
    }
    quest.description?.let { Text(it, style = MaterialTheme.typography.bodyMedium) }
    Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
        Column(Modifier.padding(16.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
            Text(
                stringResource(R.string.quest_reward, stringResource(difficultyName(quest.difficulty)), quest.xpAward),
            )
            if (quest.bounty.total > 0) Text(stringResource(R.string.quest_bounty, quest.bounty.total))
            Text(
                stringResource(
                    R.string.quest_assignee,
                    quest.assigneeId?.let { names[it] } ?: stringResource(R.string.quest_everyone),
                ),
            )
            formatDue(quest)?.let {
                Text(
                    stringResource(R.string.quest_due, it),
                    color =
                        if (isOverdue(
                                quest,
                            )
                        ) {
                            MaterialTheme.colorScheme.error
                        } else {
                            MaterialTheme.colorScheme.onSecondaryContainer
                        },
                )
            }
            quest.recurrence?.let {
                Text(stringResource(R.string.quest_repeats, describeRule(it.rrule)))
                Text(stringResource(R.string.quest_streaks, it.streak, it.bestStreak))
            }
            quest.acceptedBy?.let { Text(stringResource(R.string.quest_accepted_by, names[it] ?: "?")) }
        }
    }
    if (item.pendingSync) Text(stringResource(R.string.quest_pending_sync))
    quest.completion?.let { completion ->
        val by = completion.completedBy?.let { names[it] } ?: "?"
        Text(stringResource(R.string.quest_completed_by, by), style = MaterialTheme.typography.titleMedium)
        quest.story?.completionText?.let { Text(it, style = MaterialTheme.typography.bodyLarge) }
    }
}

@Composable
private fun Steps(
    quest: Quest,
    me: Me,
    members: List<Member>,
    busy: Boolean,
    check: (String, Boolean) -> Unit,
) {
    if (quest.steps.isEmpty()) return
    val names = members.associate { it.userId to it.displayName }
    Text(stringResource(R.string.quest_steps), style = MaterialTheme.typography.titleSmall)
    quest.steps.forEach { step ->
        Row(verticalAlignment = Alignment.CenterVertically) {
            Checkbox(
                checked = step.doneAt != null,
                onCheckedChange = { check(step.id, it) },
                enabled = quest.isOpen && !busy && (step.doneAt == null || step.doneBy == me.userId),
            )
            Text(step.title, Modifier.weight(1f))
            step.doneBy?.let { Text(names[it] ?: "?", style = MaterialTheme.typography.bodySmall) }
        }
    }
}

@Composable
private fun PhotoProof(
    quest: Quest,
    busy: Boolean,
    upload: (Uri) -> Unit,
) {
    val pick =
        rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            uri?.let(upload)
        }
    Text(
        stringResource(if (quest.photo == null) R.string.quest_photo_hint else R.string.quest_photo_done),
        style = MaterialTheme.typography.bodySmall,
    )
    OutlinedButton(
        onClick = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
        enabled = !busy,
    ) { Text(stringResource(if (quest.photo == null) R.string.quest_photo_add else R.string.quest_photo_replace)) }
}

@Composable
private fun QuestActions(
    quest: Quest,
    me: Me,
    members: List<Member>,
    busy: Boolean,
    viewModel: QuestDetailViewModel,
) {
    var completing by remember { mutableStateOf(false) }
    var deleting by remember { mutableStateOf(false) }
    BusyButton(stringResource(R.string.quest_complete), busy) {
        if (members.size > 1) completing = true else viewModel.complete(quest, me, emptyList())
    }
    if (members.size > 1) BountyRow(quest, me, busy, viewModel::bounty)
    if (!busy) {
        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            when (quest.acceptedBy) {
                null ->
                    OutlinedButton(
                        onClick = { viewModel.setAccepted(true) },
                    ) { Text(stringResource(R.string.quest_accept)) }
                me.userId ->
                    OutlinedButton(onClick = {
                        viewModel.setAccepted(false)
                    }) { Text(stringResource(R.string.quest_unaccept)) }
            }
            OutlinedButton(onClick = { deleting = true }) { Text(stringResource(R.string.action_delete)) }
        }
    }
    if (completing) {
        HelperDialog(
            members = members.filter { it.userId != me.userId },
            onConfirm = {
                completing = false
                viewModel.complete(quest, me, it)
            },
            onDismiss = { completing = false },
        )
    }
    if (deleting) {
        AlertDialog(
            onDismissRequest = { deleting = false },
            title = { Text(stringResource(R.string.quest_delete_title)) },
            text = { Text(stringResource(R.string.quest_delete_text)) },
            confirmButton = {
                TextButton(onClick = {
                    deleting = false
                    viewModel.delete()
                }) { Text(stringResource(R.string.action_delete)) }
            },
            dismissButton = {
                TextButton(
                    onClick = { deleting = false },
                ) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
}

/** Who helped? Each helper gets the full XP too. */
@Composable
private fun HelperDialog(
    members: List<Member>,
    onConfirm: (List<String>) -> Unit,
    onDismiss: () -> Unit,
) {
    val helpers = remember { mutableStateListOf<String>() }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.quest_helpers_title)) },
        text = {
            Column {
                Text(stringResource(R.string.quest_helpers_text))
                members.forEach { member ->
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Checkbox(
                            checked = member.userId in helpers,
                            onCheckedChange = { if (it) helpers.add(member.userId) else helpers.remove(member.userId) },
                        )
                        Text(member.displayName)
                    }
                }
            }
        },
        confirmButton = {
            TextButton(onClick = { onConfirm(helpers.toList()) }) { Text(stringResource(R.string.quest_complete)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

/** "+40 XP" pops in with a spring and a haptic tick; no motion when animations are off. */
@Composable
private fun Celebration(
    reward: Reward,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    val haptics = LocalHapticFeedback.current
    val reducedMotion =
        remember {
            Settings.Global.getFloat(context.contentResolver, Settings.Global.ANIMATOR_DURATION_SCALE, 1f) == 0f
        }
    val scale = remember { Animatable(if (reducedMotion) 1f else 0.3f) }
    LaunchedEffect(reward) {
        haptics.performHapticFeedback(HapticFeedbackType.Confirm)
        if (!reducedMotion) {
            scale.animateTo(1f, spring(dampingRatio = Spring.DampingRatioMediumBouncy, stiffness = Spring.StiffnessLow))
        }
    }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.quest_done_title)) },
        text = {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(12.dp),
                modifier = Modifier.fillMaxWidth().semantics { liveRegion = LiveRegionMode.Polite },
            ) {
                Text(
                    stringResource(R.string.xp_gain, reward.xp),
                    style = MaterialTheme.typography.displayMedium,
                    color = MaterialTheme.colorScheme.primary,
                    modifier = Modifier.scale(scale.value),
                )
                if (reward.gold >
                    0
                ) {
                    Text(
                        stringResource(R.string.gold_gain, reward.gold),
                        style = MaterialTheme.typography.titleLarge,
                    )
                }
                reward.levelUp?.let { (level, title) ->
                    Text(
                        stringResource(R.string.level_up, level, stringResource(titleName(title))),
                        style = MaterialTheme.typography.titleLarge,
                    )
                }
                reward.bonuses.forEach { Text(bonusText(it), style = MaterialTheme.typography.bodyMedium) }
                if (reward.queued) Text(stringResource(R.string.quest_queued))
            }
        },
        confirmButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_ok)) } },
    )
}

private const val BOUNTY_STEP = 10

/** Put gold on the quest for whoever finishes it, or take one's stake back. */
@Composable
private fun BountyRow(
    quest: Quest,
    me: Me,
    busy: Boolean,
    onBounty: (Int) -> Unit,
) {
    val stake =
        quest.bounty.stakes
            .firstOrNull { it.userId == me.userId }
            ?.amount ?: 0
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        OutlinedButton(onClick = { onBounty(BOUNTY_STEP) }, enabled = !busy && me.gold >= BOUNTY_STEP) {
            Text(stringResource(R.string.quest_bounty_add, BOUNTY_STEP))
        }
        if (stake > 0) {
            TextButton(onClick = { onBounty(0) }, enabled = !busy) {
                Text(stringResource(R.string.quest_bounty_withdraw, stake))
            }
        }
    }
}

@Composable
private fun bonusText(bonus: Bonus): String {
    val source =
        when (bonus.source) {
            "talent" -> stringResource(R.string.bonus_talent)
            "building" -> stringResource(R.string.bonus_building)
            "pet" -> stringResource(R.string.bonus_pet)
            "combo" -> stringResource(R.string.bonus_combo)
            "xp_potion" -> stringResource(R.string.bonus_xp_potion)
            "gold_charm" -> stringResource(R.string.bonus_gold_charm)
            else -> stringResource(eventName(bonus.source))
        }
    return when {
        bonus.xpPct > 0 && bonus.goldPct > 0 -> stringResource(R.string.bonus_both, source, bonus.xpPct, bonus.goldPct)
        bonus.xpPct > 0 -> stringResource(R.string.bonus_xp, source, bonus.xpPct)
        else -> stringResource(R.string.bonus_gold, source, bonus.goldPct)
    }
}
