// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.AssistChip
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Deed
import app.questhold.data.GameRepository
import app.questhold.data.HeroProfile
import app.questhold.data.Item
import app.questhold.data.Outcome
import app.questhold.data.Pet
import app.questhold.ui.Avatar
import app.questhold.ui.ErrorText
import app.questhold.ui.LevelProgress
import app.questhold.ui.LocalFeatures
import app.questhold.ui.PET_EMOJI
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.badgeName
import app.questhold.ui.badgeStory
import app.questhold.ui.classTitle
import app.questhold.ui.difficultyName
import app.questhold.ui.error
import app.questhold.ui.fullName
import app.questhold.ui.petMood
import app.questhold.ui.petStage
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.Instant
import javax.inject.Inject

/** How often to look for a description that is still being written. */
private const val PENDING_POLL_MS = 4_000L
private const val PENDING_POLLS = 5

data class HeroProfileState(
    val profile: HeroProfile? = null,
    val deeds: List<Deed> = emptyList(),
    val items: Map<String, Item> = emptyMap(),
    val error: UiError? = null,
)

@HiltViewModel
class HeroProfileViewModel
    @Inject
    constructor(
        private val game: GameRepository,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(HeroProfileState())
        val state = mutableState.asStateFlow()

        fun load(id: String) {
            if (state.value.profile
                    ?.member
                    ?.userId == id
            ) {
                return
            }
            viewModelScope.launch {
                (game.items() as? Outcome.Ok)?.let { items ->
                    mutableState.update { it.copy(items = items.value.associateBy(Item::key)) }
                }
                (game.deeds(id) as? Outcome.Ok)?.let { deeds -> mutableState.update { it.copy(deeds = deeds.value) } }
                // A new description is written in the background: look again a few times.
                repeat(PENDING_POLLS) {
                    val result = game.profile(id)
                    mutableState.update {
                        it.copy(
                            profile = (result as? Outcome.Ok)?.value ?: it.profile,
                            error = result.error(),
                        )
                    }
                    if ((result as? Outcome.Ok)?.value?.descriptionPending != true) return@launch
                    delay(PENDING_POLL_MS)
                }
            }
        }
    }

@Composable
fun HeroProfileScreen(
    id: String,
    onBack: () -> Unit,
    viewModel: HeroProfileViewModel = hiltViewModel(),
) {
    LaunchedEffect(id) { viewModel.load(id) }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val profile = state.profile
    SubScreen(title = profile?.member?.fullName() ?: stringResource(R.string.hero_profile), onBack = onBack) {
        ErrorText(state.error)
        if (profile == null) return@SubScreen
        val member = profile.member
        Row(horizontalArrangement = Arrangement.spacedBy(16.dp), verticalAlignment = Alignment.CenterVertically) {
            Avatar(member, size = 96.dp)
            Column(Modifier.weight(1f)) {
                Text(member.fullName(), style = MaterialTheme.typography.headlineSmall)
                Text(stringResource(classTitle(profile.heroClass)), style = MaterialTheme.typography.titleMedium)
            }
        }
        LevelProgress(member)
        Card(colors = CardDefaults.cardColors(containerColor = MaterialTheme.colorScheme.secondaryContainer)) {
            Column(Modifier.padding(16.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(profile.description ?: stringResource(R.string.hero_description_pending))
                if (profile.descriptionPending) {
                    Text(stringResource(R.string.hero_description_pending), style = MaterialTheme.typography.bodySmall)
                }
            }
        }
        Stats(profile)
        val features = LocalFeatures.current
        if (features.pets) member.pet?.let { PetCard(it) }
        if (profile.badges.isNotEmpty()) {
            Text(stringResource(R.string.hero_badges), style = MaterialTheme.typography.titleMedium)
            BadgeStories(profile.badges.map { it.key })
        }
        val shown =
            profile.items
                .filter { it.displayed && features.gold }
                .mapNotNull { state.items[it.key] }
        if (shown.isNotEmpty()) {
            Text(stringResource(R.string.hero_showcase), style = MaterialTheme.typography.titleMedium)
            shown.forEach { Text("${it.emoji} ${it.name}", style = MaterialTheme.typography.bodyLarge) }
        }
        Text(stringResource(R.string.hero_deeds), style = MaterialTheme.typography.titleMedium)
        if (state.deeds.isEmpty()) Text(stringResource(R.string.hero_deeds_empty))
        state.deeds.forEach { DeedRow(it) }
    }
}

@Composable
private fun Stats(profile: HeroProfile) {
    val stats = profile.stats
    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
        Text(stringResource(R.string.hero_stats_quests, stats.questsCompleted, stats.questsHelped))
        Text(stringResource(R.string.hero_stats_streak, stats.currentDayStreak, stats.bestDayStreak))
        if (stats.favoriteChores.isNotEmpty()) {
            Text(
                stringResource(
                    R.string.hero_stats_favorites,
                    stats.favoriteChores.joinToString { "${it.title} (${it.count})" },
                ),
            )
        }
    }
}

@Composable
fun PetCard(pet: Pet) {
    Card(Modifier.fillMaxWidth()) {
        Row(
            Modifier.padding(16.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(PET_EMOJI[pet.species] ?: "🐾", style = MaterialTheme.typography.displaySmall)
            Column {
                Text(pet.name, style = MaterialTheme.typography.titleMedium)
                Text(stringResource(petStage(pet.stage)))
                pet.mood?.let { Text(stringResource(petMood(it))) }
                if (pet.power > 0) {
                    Text(
                        stringResource(R.string.pet_ability, stringResource(petAbility(pet.species)), pet.power),
                        style = MaterialTheme.typography.bodySmall,
                    )
                }
            }
        }
    }
}

@Composable
private fun DeedRow(deed: Deed) {
    Column(Modifier.fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(2.dp)) {
        Text(deed.storyTitle ?: deed.title, style = MaterialTheme.typography.bodyLarge)
        Text(
            stringResource(
                if (deed.reason == "helped") R.string.hero_deed_helped else R.string.hero_deed_completed,
                stringResource(difficultyName(deed.difficulty)),
                deed.xp,
                DateUtils.getRelativeTimeSpanString(Instant.parse(deed.completedAt).toEpochMilli()).toString(),
            ),
            style = MaterialTheme.typography.bodySmall,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
        )
    }
}

private fun petAbility(species: String) =
    when (species) {
        "dog" -> R.string.pet_ability_dog
        "cat" -> R.string.pet_ability_cat
        "owl" -> R.string.pet_ability_owl
        "fox" -> R.string.pet_ability_fox
        "dragon" -> R.string.pet_ability_dragon
        else -> R.string.pet_ability_turtle
    }

/** Earned badges; each tells its short story when tapped (ADR 0017). */
@Composable
private fun BadgeStories(keys: List<String>) {
    var open by remember { mutableStateOf<String?>(null) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        keys.forEach { key -> AssistChip(onClick = { open = key }, label = { Text(stringResource(badgeName(key))) }) }
    }
    open?.let { key ->
        AlertDialog(
            onDismissRequest = { open = null },
            title = { Text(stringResource(badgeName(key))) },
            text = { Text(stringResource(badgeStory(key))) },
            confirmButton = { TextButton(onClick = { open = null }) { Text(stringResource(R.string.action_ok)) } },
        )
    }
}
