// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.main

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.padding
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.Icon
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.NavigationBar
import androidx.compose.material3.NavigationBarItem
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.res.stringResource
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import androidx.lifecycle.viewmodel.navigation3.rememberViewModelStoreNavEntryDecorator
import androidx.navigation3.runtime.NavKey
import androidx.navigation3.runtime.entryProvider
import androidx.navigation3.runtime.rememberNavBackStack
import androidx.navigation3.runtime.rememberSaveableStateHolderNavEntryDecorator
import androidx.navigation3.ui.NavDisplay
import app.questhold.R
import app.questhold.data.Features
import app.questhold.data.Me
import app.questhold.data.Outcome
import app.questhold.data.Party
import app.questhold.data.PartyRepository
import app.questhold.data.supportedLanguage
import app.questhold.notify.Notifier
import app.questhold.notify.NotifyScheduler
import app.questhold.notify.PushRegistration
import app.questhold.ui.LocalFeatures
import app.questhold.ui.adventure.AdventureScreen
import app.questhold.ui.adventure.PerksScreen
import app.questhold.ui.feed.ChronicleTab
import app.questhold.ui.feed.FeedTab
import app.questhold.ui.hero.HeroProfileScreen
import app.questhold.ui.hero.RewardsScreen
import app.questhold.ui.hero.ShopScreen
import app.questhold.ui.hero.SwapsScreen
import app.questhold.ui.home.HouseholdTab
import app.questhold.ui.party.FeaturesScreen
import app.questhold.ui.party.PartyAdminScreen
import app.questhold.ui.profile.AccountScreen
import app.questhold.ui.profile.BackupScreen
import app.questhold.ui.profile.LinkScreen
import app.questhold.ui.profile.ProfileTab
import app.questhold.ui.profile.StyleScreen
import app.questhold.ui.quests.EditQuestScreen
import app.questhold.ui.quests.Prefill
import app.questhold.ui.quests.QuestDetailScreen
import app.questhold.ui.quests.QuestLogTab
import app.questhold.ui.stats.StatsScreen
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.put
import javax.inject.Inject

@HiltViewModel
class MainViewModel
    @Inject
    constructor(
        private val party: PartyRepository,
        private val notifier: Notifier,
        private val push: PushRegistration,
        private val scheduler: NotifyScheduler,
    ) : ViewModel() {
        val me: StateFlow<Me?> = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val currentParty: StateFlow<Party?> = party.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)

        /**
         * Sends anything queued and loads the latest state (the cache shows meanwhile), registers
         * for pushes or falls back to polling. What is on screen now counts as seen.
         */
        fun refresh() {
            viewModelScope.launch {
                val me = (party.refreshMe() as? Outcome.Ok)?.value
                // Chronicles and notifications come in the stored language: keep it in step with the app.
                val language = supportedLanguage()
                if (me != null && me.locale != language) party.updateMe(buildJsonObject { put("locale", language) })
                notifier.check(post = false)
                scheduler.poll(push.register())
            }
        }
    }

@Serializable
data object TabsKey : NavKey

@Serializable
data class QuestKey(
    val id: String,
) : NavKey

@Serializable
data class EditQuestKey(
    val id: String?,
    val prefill: Prefill? = null,
) : NavKey

@Serializable
data object StyleKey : NavKey

@Serializable
data class HeroKey(
    val id: String,
) : NavKey

@Serializable
data object ShopKey : NavKey

@Serializable
data object RewardsKey : NavKey

@Serializable
data object SwapsKey : NavKey

@Serializable
data object AdventureKey : NavKey

@Serializable
data object PerksKey : NavKey

@Serializable
data object StatsKey : NavKey

@Serializable
data object LinkKey : NavKey

@Serializable
data object BackupKey : NavKey

@Serializable
data object FeaturesKey : NavKey

@Serializable
data object AccountKey : NavKey

@Serializable
data object PartyAdminKey : NavKey

/** Signed in: party setup until the user has a party, then the tabs and their detail screens. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun MainScreen(viewModel: MainViewModel = hiltViewModel()) {
    val me by viewModel.me.collectAsStateWithLifecycle()
    LaunchedEffect(Unit) { viewModel.refresh() }
    val current = me
    when {
        current == null ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
        current.partyId == null -> PartySetupScreen()
        else -> {
            val party by viewModel.currentParty.collectAsStateWithLifecycle()
            CompositionLocalProvider(LocalFeatures provides (party?.features ?: Features())) {
                PartyNavigation(current)
            }
        }
    }
}

@Composable
private fun PartyNavigation(me: Me) {
    val backStack = rememberNavBackStack(TabsKey)
    val back: () -> Unit = { backStack.removeLastOrNull() }
    NavDisplay(
        backStack = backStack,
        onBack = back,
        entryDecorators =
            listOf(
                rememberSaveableStateHolderNavEntryDecorator(),
                rememberViewModelStoreNavEntryDecorator(),
            ),
        entryProvider =
            entryProvider {
                entry<TabsKey> {
                    Tabs(
                        me = me,
                        openQuest = { backStack.add(QuestKey(it)) },
                        newQuest = { backStack.add(EditQuestKey(null)) },
                        open = { backStack.add(it) },
                    )
                }
                entry<QuestKey> { key ->
                    QuestDetailScreen(
                        id = key.id,
                        me = me,
                        onBack = back,
                        onEdit = { backStack.add(EditQuestKey(key.id)) },
                    )
                }
                entry<EditQuestKey> { key -> EditQuestScreen(id = key.id, onDone = back, prefill = key.prefill) }
                entry<StyleKey> { StyleScreen(onBack = back) }
                entry<HeroKey> { key -> HeroProfileScreen(id = key.id, onBack = back) }
                entry<ShopKey> { ShopScreen(onBack = back) }
                entry<RewardsKey> { RewardsScreen(onBack = back) }
                entry<SwapsKey> { SwapsScreen(onBack = back) }
                entry<AdventureKey> { AdventureScreen(onBack = back) }
                entry<PerksKey> { PerksScreen(onBack = back) }
                entry<StatsKey> { StatsScreen(onBack = back) }
                entry<LinkKey> { LinkScreen(onBack = back) }
                entry<BackupKey> { BackupScreen(onBack = back) }
                entry<FeaturesKey> { FeaturesScreen(onBack = back) }
                entry<AccountKey> { AccountScreen(onBack = back) }
                entry<PartyAdminKey> { PartyAdminScreen(onBack = back) }
            },
    )
}

private enum class Tab(
    val label: Int,
    val icon: Int,
) {
    Quests(R.string.tab_quests, R.drawable.ic_tab_quests),
    Home(R.string.tab_home, R.drawable.ic_tab_home),
    Feed(R.string.tab_feed, R.drawable.ic_tab_feed),
    Chronicle(R.string.tab_chronicle, R.drawable.ic_tab_chronicle),
    Profile(R.string.tab_profile, R.drawable.ic_tab_profile),
}

@Composable
private fun Tabs(
    me: Me,
    openQuest: (String) -> Unit,
    newQuest: () -> Unit,
    open: (NavKey) -> Unit,
) {
    val chronicle = LocalFeatures.current.chronicle
    val tabs = Tab.entries.filter { it != Tab.Chronicle || chronicle }
    var selectedName by rememberSaveable { mutableStateOf(Tab.Quests.name) }
    val selected = tabs.firstOrNull { it.name == selectedName } ?: Tab.Quests
    Scaffold(
        bottomBar = {
            NavigationBar {
                tabs.forEach { tab ->
                    NavigationBarItem(
                        selected = selected == tab,
                        onClick = { selectedName = tab.name },
                        icon = { Icon(painterResource(tab.icon), contentDescription = null) },
                        label = { Text(stringResource(tab.label)) },
                    )
                }
            }
        },
    ) { padding ->
        Box(Modifier.padding(padding)) {
            when (selected) {
                Tab.Quests -> QuestLogTab(me = me, openQuest = openQuest, newQuest = newQuest)
                Tab.Home -> HouseholdTab(newQuest = { open(EditQuestKey(null, it)) })
                Tab.Feed -> FeedTab()
                Tab.Chronicle -> ChronicleTab()
                Tab.Profile -> ProfileTab(open = open)
            }
        }
    }
}
