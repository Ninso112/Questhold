// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.hero

import android.content.Context
import android.net.Uri
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.material3.FilterChip
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import androidx.hilt.lifecycle.viewmodel.compose.hiltViewModel
import androidx.lifecycle.ViewModel
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.viewModelScope
import app.questhold.R
import app.questhold.data.GameRepository
import app.questhold.data.Me
import app.questhold.data.Meta
import app.questhold.data.Outcome
import app.questhold.data.PartyRepository
import app.questhold.ui.ErrorText
import app.questhold.ui.LocalFeatures
import app.questhold.ui.UiError
import app.questhold.ui.avatarEmoji
import app.questhold.ui.error
import app.questhold.ui.frameName
import app.questhold.ui.theme.AppTheme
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
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import javax.inject.Inject

const val MAX_EPITHET = 40
private const val MAX_EMOJI_BYTES = 32

/** What the server accepts as an avatar emoji: not plain ASCII, no letters, spaces or control characters. */
fun isEmoji(text: String): Boolean =
    text.isNotEmpty() &&
        text.toByteArray().size <= MAX_EMOJI_BYTES &&
        text.any { it.code > ASCII_MAX } &&
        text.none { it.isLetter() || it.isWhitespace() || it.isISOControl() }

private const val ASCII_MAX = 127

data class HeroEditState(
    val busy: Boolean = false,
    val error: UiError? = null,
)

@HiltViewModel
class HeroEditViewModel
    @Inject
    constructor(
        @param:ApplicationContext private val context: Context,
        private val party: PartyRepository,
        private val game: GameRepository,
    ) : ViewModel() {
        val meta = party.meta.stateIn(viewModelScope, SharingStarted.Eagerly, null)
        private val mutableState = MutableStateFlow(HeroEditState())
        val state = mutableState.asStateFlow()

        fun refresh() {
            viewModelScope.launch { party.refreshMeta() }
        }

        fun upload(uri: Uri) =
            run {
                val jpeg = withContext(Dispatchers.Default) { squareJpeg(context.contentResolver, uri) }
                if (jpeg == null) {
                    mutableState.update { it.copy(error = UiError.Res(R.string.hero_picture_unreadable)) }
                    Outcome.Ok(Unit)
                } else {
                    game.uploadAvatar(jpeg)
                }
            }

        fun removePicture() = run { game.deleteAvatar() }

        fun setEmoji(emoji: String?) {
            if (emoji != null && !isEmoji(emoji)) {
                mutableState.update { it.copy(error = UiError.Res(R.string.hero_emoji_invalid)) }
                return
            }
            update("avatar_icon", emoji?.let(::JsonPrimitive) ?: JsonNull)
        }

        fun setFrame(frame: String?) = update("avatar_frame", frame?.let(::JsonPrimitive) ?: JsonNull)

        fun setEpithet(epithet: String) {
            val trimmed = epithet.trim()
            if (trimmed.length > MAX_EPITHET) {
                mutableState.update { it.copy(error = UiError.Res(R.string.hero_epithet_invalid)) }
                return
            }
            update("epithet", trimmed.ifEmpty { null }?.let(::JsonPrimitive) ?: JsonNull)
        }

        fun buyShield() = run { game.buyShield() }

        private fun update(
            key: String,
            value: JsonElement,
        ) = run { party.updateMe(JsonObject(mapOf(key to value))) }

        private fun run(call: suspend () -> Outcome<*>) {
            if (state.value.busy) return
            mutableState.update { it.copy(busy = true, error = null) }
            viewModelScope.launch {
                val result = call()
                mutableState.update { it.copy(busy = false, error = it.error ?: result.error()) }
            }
        }
    }

/** The player's own hero: picture or emoji, frame, epithet, theme, gold and streak shields. */
@Composable
fun HeroEditSection(
    me: Me,
    viewModel: HeroEditViewModel = hiltViewModel(),
) {
    LaunchedEffect(Unit) { viewModel.refresh() }
    val meta by viewModel.meta.collectAsStateWithLifecycle()
    val state by viewModel.state.collectAsStateWithLifecycle()
    ErrorText(state.error)
    PictureRow(me, meta, state.busy, viewModel)
    EmojiRow(me, state.busy, viewModel::setEmoji)
    meta?.let { current ->
        FrameRow(me, current, viewModel::setFrame)
        if (me.level >= current.unlocks.epithetLevel) {
            EpithetField(me.epithet.orEmpty(), viewModel::setEpithet)
        } else {
            Hint(stringResource(R.string.hero_epithet_locked, current.unlocks.epithetLevel))
        }
        ThemeRow(me.level, current)
        GoldRow(me, current, state.busy, viewModel::buyShield)
    }
}

@Composable
private fun Hint(text: String) =
    Text(text, style = MaterialTheme.typography.bodySmall, color = MaterialTheme.colorScheme.onSurfaceVariant)

@Composable
private fun PictureRow(
    me: Me,
    meta: Meta?,
    busy: Boolean,
    viewModel: HeroEditViewModel,
) {
    val pick =
        rememberLauncherForActivityResult(ActivityResultContracts.PickVisualMedia()) { uri ->
            uri?.let(viewModel::upload)
        }
    Text(stringResource(R.string.hero_picture), style = MaterialTheme.typography.titleSmall)
    Hint(
        stringResource(
            if (meta?.avatarPortraits == true && LocalFeatures.current.portraits) {
                R.string.hero_picture_portrait_hint
            } else {
                R.string.hero_picture_hint
            },
        ),
    )
    Row(horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        OutlinedButton(
            onClick = { pick.launch(PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly)) },
            enabled = !busy,
        ) { Text(stringResource(R.string.hero_picture_choose)) }
        if (me.avatarRev != null) {
            TextButton(onClick = viewModel::removePicture, enabled = !busy) {
                Text(stringResource(R.string.hero_picture_remove))
            }
        }
    }
    if (me.avatarStatus == "painting") Hint(stringResource(R.string.hero_picture_painting))
}

@Composable
private fun EmojiRow(
    me: Me,
    busy: Boolean,
    onSave: (String?) -> Unit,
) {
    val current = avatarEmoji(me.avatarIcon).orEmpty()
    var emoji by remember(current) { mutableStateOf(current) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = emoji,
            onValueChange = { emoji = it.trim() },
            label = { Text(stringResource(R.string.hero_emoji)) },
            supportingText = { Text(stringResource(R.string.hero_emoji_hint)) },
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        if (emoji != current) {
            TextButton(onClick = { onSave(emoji.ifEmpty { null }) }, enabled = !busy) {
                Text(stringResource(R.string.action_save))
            }
        }
    }
}

@Composable
private fun FrameRow(
    me: Me,
    meta: Meta,
    onPick: (String?) -> Unit,
) {
    Text(stringResource(R.string.hero_frame), style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(
            selected = me.avatarFrame == null,
            onClick = { onPick(null) },
            label = { Text(stringResource(R.string.hero_frame_none)) },
        )
        meta.unlocks.frames.forEach { frame ->
            val unlocked = me.level >= frame.level
            FilterChip(
                selected = me.avatarFrame == frame.key,
                onClick = { onPick(frame.key) },
                enabled = unlocked,
                label = {
                    Text(
                        if (unlocked) {
                            stringResource(frameName(frame.key))
                        } else {
                            stringResource(R.string.unlock_at_level, stringResource(frameName(frame.key)), frame.level)
                        },
                    )
                },
            )
        }
    }
}

@Composable
private fun EpithetField(
    current: String,
    onSave: (String) -> Unit,
) {
    var epithet by remember(current) { mutableStateOf(current) }
    Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        OutlinedTextField(
            value = epithet,
            onValueChange = { epithet = it.take(MAX_EPITHET) },
            label = { Text(stringResource(R.string.hero_epithet)) },
            supportingText = { Text(stringResource(R.string.hero_epithet_hint)) },
            singleLine = true,
            modifier = Modifier.weight(1f),
        )
        if (epithet != current) TextButton(onClick = { onSave(epithet) }) { Text(stringResource(R.string.action_save)) }
    }
}

@Composable
private fun ThemeRow(
    level: Int,
    meta: Meta,
) {
    val context = LocalContext.current
    val selected by AppTheme.current.collectAsState()
    Text(stringResource(R.string.hero_theme), style = MaterialTheme.typography.titleSmall)
    FlowRow(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        FilterChip(
            selected = selected == null,
            onClick = { AppTheme.set(context, null) },
            label = { Text(stringResource(R.string.hero_theme_system)) },
        )
        meta.unlocks.themes.filter { it.key in AppTheme.keys }.forEach { theme ->
            val unlocked = level >= theme.level
            val name = stringResource(themeName(theme.key))
            FilterChip(
                selected = selected == theme.key,
                onClick = { AppTheme.set(context, theme.key) },
                enabled = unlocked,
                label = { Text(if (unlocked) name else stringResource(R.string.unlock_at_level, name, theme.level)) },
            )
        }
    }
}

private fun themeName(key: String): Int =
    when (key) {
        "ember" -> R.string.theme_ember
        "forest" -> R.string.theme_forest
        "ocean" -> R.string.theme_ocean
        "royal" -> R.string.theme_royal
        else -> R.string.theme_starlight
    }

@Composable
private fun GoldRow(
    me: Me,
    meta: Meta,
    busy: Boolean,
    onBuyShield: () -> Unit,
) {
    // Shields guard the streak, which is always on; only buying them needs gold.
    val gold = LocalFeatures.current.gold
    Column(verticalArrangement = Arrangement.spacedBy(4.dp), modifier = Modifier.fillMaxWidth()) {
        if (gold) Text(stringResource(R.string.gold_amount, me.gold), style = MaterialTheme.typography.titleMedium)
        Text(stringResource(R.string.shields_held, me.shields.held, meta.prices.maxShields))
        if (me.shields.freeAvailable) Hint(stringResource(R.string.shields_free))
        Hint(stringResource(R.string.shields_hint))
        if (gold && me.shields.held < meta.prices.maxShields) {
            OutlinedButton(onClick = onBuyShield, enabled = !busy && me.gold >= meta.prices.shield) {
                Text(stringResource(R.string.shields_buy, meta.prices.shield))
            }
        }
    }
}
