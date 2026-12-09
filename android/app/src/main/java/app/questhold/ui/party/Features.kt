// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.party

import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.selection.toggleable
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.Features
import app.questhold.data.PartyRepository
import app.questhold.ui.ErrorText
import app.questhold.ui.Feature
import app.questhold.ui.ListCard
import app.questhold.ui.SubScreen
import app.questhold.ui.UiError
import app.questhold.ui.alsoSwitched
import app.questhold.ui.error
import app.questhold.ui.on
import dagger.hilt.android.lifecycle.HiltViewModel
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharingStarted
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.map
import kotlinx.coroutines.flow.stateIn
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import javax.inject.Inject

data class FeaturesState(
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class FeaturesViewModel
    @Inject
    constructor(
        private val repository: PartyRepository,
    ) : ViewModel() {
        val features = repository.party.map { it?.features }.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        val admin =
            repository.me
                .map { it?.partyRole == "admin" }
                .stateIn(viewModelScope, SharingStarted.Eagerly, false)
        private val mutableState = MutableStateFlow(FeaturesState())
        val state = mutableState.asStateFlow()

        fun set(
            feature: Feature,
            on: Boolean,
        ) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = repository.setFeature(feature.key, on)
                mutableState.update { it.copy(busy = false, error = result.error()) }
            }
        }
    }

/** Which game systems the party plays with; admins switch them, everyone else reads along. */
@Composable
fun FeaturesScreen(
    onBack: () -> Unit,
    viewModel: FeaturesViewModel = hiltViewModel(),
) {
    val features by viewModel.features.collectAsStateWithLifecycle()
    val admin by viewModel.admin.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    SubScreen(title = stringResource(R.string.features_title), onBack = onBack) {
        Text(stringResource(R.string.features_hint))
        if (!admin) Text(stringResource(R.string.features_admins_only), style = MaterialTheme.typography.bodySmall)
        ErrorText(state.error)
        val current = features ?: return@SubScreen
        FeatureList(current, enabled = admin && !state.busy, onChange = viewModel::set)
    }
}

/** One switch per system, with what it does and what it needs. */
@Composable
fun FeatureList(
    features: Features,
    enabled: Boolean,
    onChange: (Feature, Boolean) -> Unit,
) {
    Feature.entries.forEach { feature ->
        val on = features.on(feature)
        ListCard {
            Row(
                Modifier
                    .fillMaxWidth()
                    .toggleable(
                        value = on,
                        enabled = enabled,
                        role = Role.Switch,
                        onValueChange = { onChange(feature, it) },
                    ),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Column(Modifier.weight(1f)) {
                    Text(stringResource(feature.title), style = MaterialTheme.typography.titleMedium)
                    Text(stringResource(feature.description), style = MaterialTheme.typography.bodySmall)
                    DependencyNote(feature)
                }
                Switch(checked = on, onCheckedChange = null, enabled = enabled)
            }
        }
    }
}

@Composable
private fun DependencyNote(feature: Feature) {
    val needs = feature.alsoSwitched(true).map { stringResource(it.title) }
    val dependants = feature.alsoSwitched(false).map { stringResource(it.title) }
    val color = MaterialTheme.colorScheme.primary
    if (needs.isNotEmpty()) {
        Text(
            stringResource(R.string.features_needs, needs.joinToString(", ")),
            style = MaterialTheme.typography.bodySmall,
            color = color,
        )
    }
    if (dependants.isNotEmpty()) {
        Text(
            stringResource(R.string.features_off_too, dependants.joinToString(", ")),
            style = MaterialTheme.typography.bodySmall,
            color = color,
        )
    }
}
