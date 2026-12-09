// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.Card
import androidx.compose.material3.CardDefaults
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Boss
import app.questhold.data.Features
import app.questhold.data.GameRepository
import app.questhold.data.Member
import app.questhold.data.Outcome
import app.questhold.data.Party
import app.questhold.data.PartyRepository
import app.questhold.data.PartyStats
import app.questhold.ui.Avatar
import app.questhold.ui.LevelProgress
import app.questhold.ui.ListRowCard
import app.questhold.ui.bannerFor
import app.questhold.ui.fullName
import app.questhold.ui.partyTitleName
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import javax.inject.Inject

@HiltViewModel
class PartyPlayViewModel
    @Inject
    constructor(
        private val game: GameRepository,
        private val party: PartyRepository,
    ) : ViewModel() {
        private val mutableBoss = MutableStateFlow<Boss?>(null)
        val boss = mutableBoss.asStateFlow()
        private val mutableStats = MutableStateFlow<PartyStats?>(null)
        val stats = mutableStats.asStateFlow()
        val banners =
            party.meta
                .map {
                    it?.unlocks?.banners.orEmpty()
                }.stateIn(viewModelScope, SharingStarted.Eagerly, emptyList())
        val openSwaps = party.swaps.map { it.orEmpty().size }.stateIn(viewModelScope, SharingStarted.Eagerly, 0)

        /** Loads what the party plays with: no boss or swaps where they are off. */
        fun refresh(features: Features) {
            viewModelScope.launch {
                mutableBoss.value = if (features.boss) (game.boss() as? Outcome.Ok)?.value else null
                (game.stats() as? Outcome.Ok)?.let { mutableStats.value = it.value }
                if (features.swaps) party.refreshSwaps()
            }
        }
    }

/** The party: its level and banner, this week's boss, who did what lately, and its members. */
@Composable
fun PartyPlaySection(
    party: Party,
    openHero: (String) -> Unit,
    openShop: () -> Unit,
    openRewards: () -> Unit,
    openSwaps: () -> Unit,
    openAdventure: () -> Unit,
    openPerks: () -> Unit,
    viewModel: PartyPlayViewModel = hiltViewModel(),
) {
    val features = party.features
    LaunchedEffect(party.id, features) { viewModel.refresh(features) }
    val boss by viewModel.boss.collectAsStateWithLifecycle()
    val stats by viewModel.stats.collectAsStateWithLifecycle()
    val banners by viewModel.banners.collectAsStateWithLifecycle()
    val swapCount by viewModel.openSwaps.collectAsStateWithLifecycle()
    val banner = bannerFor(party.level, banners)
    Text(listOfNotNull(banner, party.name).joinToString(" "), style = MaterialTheme.typography.titleLarge)
    PartyLevel(party)
    boss?.takeIf { features.boss }?.let { BossCard(it, features.gold) }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (features.adventure || features.duels) {
            OutlinedButton(onClick = openAdventure) {
                Text(stringResource(if (features.adventure) R.string.adventure_title else R.string.duels_title))
            }
        }
        if (features.perks) OutlinedButton(onClick = openPerks) { Text(stringResource(R.string.perks_title)) }
        if (features.gold) {
            OutlinedButton(onClick = openShop) { Text(stringResource(R.string.shop_title)) }
            OutlinedButton(onClick = openRewards) { Text(stringResource(R.string.rewards_title)) }
        }
        if (features.swaps) {
            OutlinedButton(onClick = openSwaps) {
                Text(
                    if (swapCount > 0) {
                        stringResource(R.string.swaps_title_count, swapCount)
                    } else {
                        stringResource(R.string.swaps_title)
                    },
                )
            }
        }
    }
    stats?.let { Load(it, party.members) }
    party.members.forEach { member -> MemberCard(member) { openHero(member.userId) } }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun PartyLevel(party: Party) {
    val span = (party.levelXpNext - party.levelXpStart).coerceAtLeast(1)
    val progress = ((party.xp - party.levelXpStart).toFloat() / span).coerceIn(0f, 1f)
    val label = stringResource(R.string.party_level, party.level, stringResource(partyTitleName(party.titleKey)))
    Column(
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.clearAndSetSemantics { contentDescription = label },
    ) {
        Text(label, style = MaterialTheme.typography.titleMedium)
        LinearWavyProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun BossCard(
    boss: Boss,
    gold: Boolean,
) {
    val defeated = boss.defeatedAt != null
    val colors = MaterialTheme.colorScheme
    Card(
        colors =
            CardDefaults.cardColors(
                containerColor = if (defeated) colors.tertiaryContainer else colors.errorContainer,
            ),
    ) {
        Column(Modifier.padding(16.dp).fillMaxWidth(), verticalArrangement = Arrangement.spacedBy(8.dp)) {
            Text(stringResource(R.string.boss_title, boss.name), style = MaterialTheme.typography.titleMedium)
            Text(if (defeated) boss.defeatText else boss.description)
            val left = (boss.hp - boss.damage).coerceAtLeast(0)
            val hp = stringResource(R.string.boss_hp, left, boss.hp)
            LinearWavyProgressIndicator(
                progress = { left.toFloat() / boss.hp.coerceAtLeast(1) },
                modifier = Modifier.fillMaxWidth().clearAndSetSemantics { contentDescription = hp },
            )
            Text(
                when {
                    defeated && gold -> stringResource(R.string.boss_defeated, boss.reward ?: 0)
                    defeated -> stringResource(R.string.boss_defeated_plain)
                    else -> hp
                },
                style = MaterialTheme.typography.bodySmall,
            )
            boss.previous?.let {
                Text(
                    stringResource(
                        if (it.defeated) R.string.boss_previous_defeated else R.string.boss_previous_escaped,
                        it.name,
                    ),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
    }
}

/** Who did how much in the last days: one bar per member, relative to the busiest. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
private fun Load(
    stats: PartyStats,
    members: List<Member>,
) {
    val names = members.associate { it.userId to it.displayName }
    val most = stats.members.maxOfOrNull { it.xp }?.coerceAtLeast(1) ?: 1
    Text(stringResource(R.string.party_load, stats.days), style = MaterialTheme.typography.titleSmall)
    stats.members.forEach { member ->
        val label =
            stringResource(
                R.string.party_load_member,
                names[member.userId] ?: "?",
                member.xp,
                member.questsCompleted,
                member.questsHelped,
            )
        Column(Modifier.clearAndSetSemantics { contentDescription = label }) {
            Text(label, style = MaterialTheme.typography.bodySmall)
            LinearWavyProgressIndicator(progress = { member.xp.toFloat() / most }, modifier = Modifier.fillMaxWidth())
        }
    }
}

@Composable
private fun MemberCard(
    member: Member,
    onClick: () -> Unit,
) {
    ListRowCard(Modifier.clickable(role = Role.Button, onClick = onClick)) {
        Avatar(member)
        Column(Modifier.weight(1f)) {
            Text(member.fullName(), style = MaterialTheme.typography.titleMedium)
            LevelProgress(member)
        }
    }
}
