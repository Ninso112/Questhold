// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.party

import android.text.format.DateUtils
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.text.selection.SelectionContainer
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Api
import app.questhold.data.Invite
import app.questhold.data.Member
import app.questhold.data.MemberUpdate
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.data.ResetCode
import app.questhold.data.outcome
import app.questhold.ui.ErrorText
import app.questhold.ui.ListCard
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.error
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import java.time.Instant
import javax.inject.Inject

data class AdminState(
    val invites: List<Invite> = emptyList(),
    /** The last reset code and whose it is, shown until the admin leaves. */
    val resetCode: Pair<String, ResetCode>? = null,
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class PartyAdminViewModel
    @Inject
    constructor(
        private val api: Api,
        private val party: PartyRepository,
    ) : ViewModel() {
        val me = party.me.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val members = party.party.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(AdminState())
        val state = mutableState.asStateFlow()

        fun refresh() = run { loadInvites() }

        private suspend fun loadInvites(): Outcome<*> {
            val result = outcome { api.invites().items }
            if (result is Outcome.Ok) mutableState.update { it.copy(invites = result.value) }
            return result
        }

        fun createInvite() =
            run {
                val result = party.createInvite()
                loadInvites()
                result
            }

        fun revoke(invite: Invite) =
            run {
                val result = outcome { api.revokeInvite(invite.id) }
                loadInvites()
                result
            }

        fun setRole(
            member: Member,
            role: String,
        ) = changeMembers { api.updateMember(member.userId, MemberUpdate(role)) }

        fun remove(member: Member) = changeMembers { api.removeMember(member.userId) }

        fun resetCode(member: Member) =
            run {
                val result = outcome { api.resetCode(member.userId) }
                if (result is Outcome.Ok) {
                    mutableState.update {
                        it.copy(
                            resetCode = member.displayName to result.value,
                        )
                    }
                }
                result
            }

        private fun changeMembers(call: suspend () -> Any) =
            run {
                val result = outcome { call() }
                party.refreshParty()
                result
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

/** For party admins: open invites, members' roles, removing members and password reset codes. */
@Composable
fun PartyAdminScreen(
    onBack: () -> Unit,
    viewModel: PartyAdminViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val state by viewModel.state.collectAsStateWithLifecycle()
    val me by viewModel.me.collectAsStateWithLifecycle()
    val party by viewModel.members.collectAsStateWithLifecycle()
    var removing by remember { mutableStateOf<Member?>(null) }
    SubScreen(title = stringResource(R.string.admin_title), onBack = onBack) {
        ErrorText(state.error)
        state.resetCode?.let { (name, code) ->
            ListCard {
                Text(stringResource(R.string.admin_reset_code_for, name), style = MaterialTheme.typography.titleSmall)
                SelectionContainer { Text(code.code, style = MaterialTheme.typography.headlineSmall) }
                Text(
                    stringResource(R.string.admin_reset_code_hint, relative(code.expiresAt)),
                    style = MaterialTheme.typography.bodySmall,
                )
            }
        }
        Text(stringResource(R.string.admin_members), style = MaterialTheme.typography.titleMedium)
        party?.members.orEmpty().forEach { member ->
            MemberCard(member, member.userId == me?.userId, state.busy, viewModel, onRemove = { removing = member })
        }
        Text(stringResource(R.string.admin_invites), style = MaterialTheme.typography.titleMedium)
        if (state.invites.isEmpty()) Text(stringResource(R.string.admin_invites_empty))
        state.invites.forEach { invite ->
            ListCard {
                SelectionContainer { Text(invite.code, style = MaterialTheme.typography.titleMedium) }
                Text(
                    stringResource(
                        R.string.admin_invite_row,
                        invite.uses,
                        invite.maxUses,
                        relative(invite.expiresAt),
                    ),
                    style = MaterialTheme.typography.bodySmall,
                )
                TextButton(onClick = { viewModel.revoke(invite) }, enabled = !state.busy) {
                    Text(stringResource(R.string.admin_invite_revoke))
                }
            }
        }
        OutlinedButton(onClick = viewModel::createInvite, enabled = !state.busy) {
            Text(stringResource(R.string.party_invite))
        }
    }
    removing?.let { member ->
        AlertDialog(
            onDismissRequest = { removing = null },
            title = { Text(stringResource(R.string.admin_remove)) },
            text = { Text(stringResource(R.string.admin_remove_confirm, member.displayName)) },
            confirmButton = {
                TextButton(onClick = {
                    removing = null
                    viewModel.remove(member)
                }) { Text(stringResource(R.string.admin_remove)) }
            },
            dismissButton = {
                TextButton(onClick = { removing = null }) { Text(stringResource(R.string.action_cancel)) }
            },
        )
    }
}

/** "in 3 hours", "in 6 days". */
private fun relative(instant: String) =
    DateUtils.getRelativeTimeSpanString(Instant.parse(instant).toEpochMilli()).toString()

@Composable
private fun MemberCard(
    member: Member,
    self: Boolean,
    busy: Boolean,
    viewModel: PartyAdminViewModel,
    onRemove: () -> Unit,
) {
    val admin = member.partyRole == "admin"
    ListCard {
        Text(member.displayName, style = MaterialTheme.typography.titleMedium)
        Text(
            "@${member.username} · " +
                stringResource(if (admin) R.string.admin_role_admin else R.string.admin_role_member),
            style = MaterialTheme.typography.bodySmall,
        )
        FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TextButton(onClick = { viewModel.setRole(member, if (admin) "member" else "admin") }, enabled = !busy) {
                Text(stringResource(if (admin) R.string.admin_make_member else R.string.admin_make_admin))
            }
            if (!self) {
                TextButton(onClick = { viewModel.resetCode(member) }, enabled = !busy) {
                    Text(stringResource(R.string.admin_reset_code))
                }
                TextButton(onClick = onRemove, enabled = !busy) { Text(stringResource(R.string.admin_remove)) }
            }
        }
    }
}
