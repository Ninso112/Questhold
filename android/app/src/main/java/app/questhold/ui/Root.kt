// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
import app.questhold.data.AuthRepository
import app.questhold.data.Session
import app.questhold.ui.main.MainScreen
import app.questhold.ui.onboarding.LoginScreen
import app.questhold.ui.onboarding.RegisterScreen
import app.questhold.ui.onboarding.ServerSetupScreen
import app.questhold.update.UpdatePrompt
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.combine
import kotlinx.coroutines.flow.stateIn
import kotlinx.serialization.Serializable
import javax.inject.Inject

/** Where the app is: decides which part of the navigation is shown. */
sealed interface AppState {
    data object Loading : AppState

    data object NeedsServer : AppState

    data object SignedOut : AppState

    data class SignedIn(
        val session: Session,
    ) : AppState
}

@HiltViewModel
class RootViewModel
    @Inject
    constructor(
        repository: AuthRepository,
    ) : ViewModel() {
        val state: StateFlow<AppState> =
            combine(repository.serverUrl, repository.session) { url, session ->
                when {
                    url == null -> AppState.NeedsServer
                    session == null -> AppState.SignedOut
                    else -> AppState.SignedIn(session)
                }
            }.stateIn(viewModelScope, SharingStarted.Eagerly, AppState.Loading)
    }

@Serializable
data object LoginKey : NavKey

@Serializable
data object RegisterKey : NavKey

@Serializable
data object ChangeServerKey : NavKey

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun QuestholdRoot(viewModel: RootViewModel = hiltViewModel()) {
    val state by viewModel.state.collectAsStateWithLifecycle()
    when (val current = state) {
        AppState.Loading ->
            Box(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) { LoadingIndicator() }
        AppState.NeedsServer -> ServerSetupScreen(onDone = {})
        AppState.SignedOut -> SignedOutNavigation()
        is AppState.SignedIn -> MainScreen()
    }
    UpdatePrompt()
}

@Composable
private fun SignedOutNavigation() {
    val backStack = rememberNavBackStack(LoginKey)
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
                entry<LoginKey> {
                    LoginScreen(
                        onRegister = { backStack.add(RegisterKey) },
                        onChangeServer = { backStack.add(ChangeServerKey) },
                    )
                }
                entry<RegisterKey> { RegisterScreen(onBack = back) }
                entry<ChangeServerKey> { ServerSetupScreen(onDone = back, onBack = back) }
            },
    )
}
