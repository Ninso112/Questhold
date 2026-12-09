// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.profile

import android.content.Intent
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.Button
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.LinkState
import app.questhold.data.Outcome
import app.questhold.data.ServerStore
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.first
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class LinkScreenState(
    val link: LinkState? = null,
    /** Full addresses of a link just made: shown this once. */
    val calendar: String? = null,
    val board: String? = null,
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class LinkViewModel
    @Inject
    constructor(
        private val api: Api,
        private val server: ServerStore,
    ) : ViewModel() {
        private val mutableState = MutableStateFlow(LinkScreenState())
        val state = mutableState.asStateFlow()

        fun refresh() =
            run {
                outcome { api.linkState() }.also { r -> r.ok { mutableState.update { s -> s.copy(link = it) } } }
            }

        fun create() =
            run {
                val result = outcome { api.createLink() }
                result.ok { link ->
                    val base =
                        server.url
                            .first()
                            .orEmpty()
                            .trimEnd('/')
                    mutableState.update {
                        it.copy(
                            link = LinkState(true, link.createdAt),
                            calendar = base + link.calendarPath,
                            board = base + link.boardPath,
                        )
                    }
                }
                result
            }

        fun delete() =
            run {
                val result = outcome { api.deleteLink() }
                result.ok { mutableState.update { LinkScreenState(link = LinkState(false)) } }
                result
            }

        private inline fun <T> Outcome<T>.ok(block: (T) -> Unit) {
            if (this is Outcome.Ok) block(value)
        }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** The member's private link: a calendar subscription and a kitchen board (ADR 0018). */
@Composable
fun LinkScreen(
    onBack: () -> Unit,
    viewModel: LinkViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.link_title), onBack = onBack) {
        Text(stringResource(R.string.link_hint))
        Text(stringResource(R.string.link_warning), style = MaterialTheme.typography.bodySmall)
        ErrorText(state.error)
        val active = state.link?.active == true
        state.calendar?.let { Address(stringResource(R.string.link_calendar), it) }
        state.board?.let { Address(stringResource(R.string.link_board), it) }
        if (active && state.calendar == null) Text(stringResource(R.string.link_active))
        Button(onClick = viewModel::create, enabled = !state.busy && state.link != null) {
            Text(stringResource(if (active) R.string.link_renew else R.string.link_create))
        }
        if (active) {
            TextButton(
                onClick = viewModel::delete,
                enabled = !state.busy,
            ) { Text(stringResource(R.string.link_delete)) }
        }
    }
}

@Composable
private fun Address(
    label: String,
    url: String,
) {
    val context = LocalContext.current
    Text(label, style = MaterialTheme.typography.titleMedium)
    SelectionContainer { Text(url, style = MaterialTheme.typography.bodySmall) }
    OutlinedButton(onClick = {
        val send = Intent(Intent.ACTION_SEND).setType("text/plain").putExtra(Intent.EXTRA_TEXT, url)
        context.startActivity(Intent.createChooser(send, label))
    }) { Text(stringResource(R.string.link_share)) }
}
