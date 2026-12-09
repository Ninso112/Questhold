// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LinearWavyProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.clearAndSetSemantics
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import app.questhold.R
import app.questhold.data.Character
import app.questhold.data.Quest
import java.time.Instant
import java.time.LocalDate
import java.time.LocalTime
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle
import java.util.Locale

val DIFFICULTIES = listOf("trivial", "easy", "medium", "hard", "epic")

/** Avatar icons a player can pick; the server stores the key. */
val AVATARS =
    linkedMapOf(
        "fox" to "🦊",
        "owl" to "🦉",
        "cat" to "🐱",
        "dragon" to "🐉",
        "unicorn" to "🦄",
        "frog" to "🐸",
        "wizard" to "🧙",
        "knight" to "🛡️",
        "mushroom" to "🍄",
        "rocket" to "🚀",
    )

@Composable
fun appLocale(): Locale = LocalConfiguration.current.locales[0]

/** "12 Mar 2027, 18:00" in the app language; the date alone without a time. */
@Composable
fun formatDue(quest: Quest): String? {
    val date = quest.dueDate?.let(LocalDate::parse) ?: return null
    val locale = appLocale()
    val day = date.format(DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM).withLocale(locale))
    val time =
        quest.dueTime?.let {
            LocalTime.parse(it).format(DateTimeFormatter.ofLocalizedTime(FormatStyle.SHORT).withLocale(locale))
        }
    return if (time == null) day else "$day, $time"
}

fun isOverdue(quest: Quest): Boolean = quest.isOpen && quest.dueAt?.let { Instant.parse(it) < Instant.now() } == true

@Composable
fun formatDay(day: String): String = formatDay(day, appLocale())

fun formatDay(
    day: String,
    locale: Locale,
): String = LocalDate.parse(day).format(DateTimeFormatter.ofLocalizedDate(FormatStyle.FULL).withLocale(locale))

/** The emoji for an avatar: legacy keys map to their emoji, anything else is an emoji already. */
fun avatarEmoji(icon: String?): String? = icon?.let { AVATARS[it] ?: it }

/** Picture, emoji or the name's initials on a coloured circle, inside the hero's frame. */
@Composable
fun Avatar(
    character: Character,
    size: Dp = 40.dp,
) {
    val icon = avatarEmoji(character.avatarIcon)
    val initials =
        character.displayName
            .split(' ')
            .filter { it.isNotBlank() }
            .take(2)
            .joinToString("") { it.take(1).uppercase() }
    val picture = character.avatarRev?.let { rememberAvatar(character.userId, it) }
    val frame = frameBrush(character.avatarFrame)
    val ring = if (size > 48.dp) 4.dp else 2.dp
    Box(
        modifier =
            Modifier
                .size(size)
                .then(if (frame != null) Modifier.border(ring, frame, CircleShape).padding(ring) else Modifier)
                .clip(CircleShape)
                .background(MaterialTheme.colorScheme.primaryContainer)
                .clearAndSetSemantics { },
        contentAlignment = Alignment.Center,
    ) {
        if (picture != null) {
            Image(
                picture,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
            )
        } else {
            Text(
                icon ?: initials,
                style =
                    if (size >
                        48.dp
                    ) {
                        MaterialTheme.typography.headlineMedium
                    } else {
                        MaterialTheme.typography.titleMedium
                    },
                color = MaterialTheme.colorScheme.onPrimaryContainer,
            )
        }
    }
}

/** Name with the self-chosen epithet, e.g. "Alice the Unwashed". */
fun Character.fullName(): String = epithet?.let { "$displayName $it" } ?: displayName

/** Level, title and a progress bar to the next level. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun LevelProgress(character: Character) {
    val span = (character.levelXpNext - character.levelXpStart).coerceAtLeast(1)
    val progress = ((character.xp - character.levelXpStart).toFloat() / span).coerceIn(0f, 1f)
    val label =
        stringResource(
            R.string.level_progress,
            character.level,
            stringResource(titleName(character.titleKey)),
            character.xp,
            character.levelXpNext,
        )
    Column(
        verticalArrangement = Arrangement.spacedBy(8.dp),
        modifier = Modifier.clearAndSetSemantics { contentDescription = label },
    ) {
        Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.SpaceBetween) {
            Text(
                stringResource(R.string.level_title, character.level, stringResource(titleName(character.titleKey))),
                style = MaterialTheme.typography.titleMedium,
            )
            Text(
                stringResource(R.string.xp_of, character.xp, character.levelXpNext),
                style = MaterialTheme.typography.bodyMedium,
            )
        }
        LinearWavyProgressIndicator(progress = { progress }, modifier = Modifier.fillMaxWidth())
    }
}
