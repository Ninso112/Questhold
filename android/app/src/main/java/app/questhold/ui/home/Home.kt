// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.home

import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.res.stringResource
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.AuthRepository
import app.questhold.data.Session
import app.questhold.ui.FormScreen
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.launch
import javax.inject.Inject

@HiltViewModel
class HomeViewModel
    @Inject
    constructor(
        private val repository: AuthRepository,
    ) : ViewModel() {
        fun signOut() {
            viewModelScope.launch { repository.logout() }
        }
    }

/** Placeholder until the quest log arrives. */
@Composable
fun HomeScreen(
    session: Session,
    viewModel: HomeViewModel = hiltViewModel(),
) {
    FormScreen(
        title = stringResource(R.string.home_title, session.displayName),
        subtitle = stringResource(R.string.home_body),
    ) {
        OutlinedButton(onClick = viewModel::signOut) { Text(stringResource(R.string.home_sign_out)) }
    }
}
