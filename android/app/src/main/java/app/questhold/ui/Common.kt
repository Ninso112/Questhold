// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import androidx.annotation.StringRes
import androidx.appcompat.app.AppCompatDelegate
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.widthIn
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.Card
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.LoadingIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.TopAppBar
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.core.os.LocaleListCompat
import app.questhold.BuildConfig
import app.questhold.R
import app.questhold.data.Outcome
import app.questhold.data.appLanguage
import java.util.Locale

/** An error to show: either the server's (already translated) message or one of ours. */
sealed interface UiError {
    data class Text(
        val text: String,
    ) : UiError

    data class Res(
        @param:StringRes val id: Int,
    ) : UiError
}

/** The error for a failed [Outcome], or null on success. */
fun Outcome<*>.error(): UiError? =
    when (this) {
        is Outcome.Ok -> null
        is Outcome.Refused -> UiError.Text(message)
        Outcome.Offline -> UiError.Res(R.string.error_offline)
        Outcome.Unexpected -> UiError.Res(R.string.error_unexpected)
    }

@Composable
fun UiError.text(): String =
    when (this) {
        is UiError.Text -> text
        is UiError.Res -> stringResource(id)
    }

/** Scrollable, keyboard-aware screen with a title and the language menu. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun FormScreen(
    title: String,
    subtitle: String,
    navigation: @Composable () -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Scaffold(
        topBar = { TopAppBar(title = {}, navigationIcon = navigation, actions = { LanguageMenu() }) },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding).imePadding(), contentAlignment = Alignment.TopCenter) {
            Column(
                modifier =
                    Modifier
                        .widthIn(max = 560.dp)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 24.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(title, style = MaterialTheme.typography.displaySmall)
                Text(subtitle, style = MaterialTheme.typography.bodyLarge)
                content()
            }
        }
    }
}

/** A screen below the tabs: title bar with a back button, scrollable content. */
@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun SubScreen(
    title: String,
    onBack: () -> Unit,
    actions: @Composable RowScope.() -> Unit = {},
    content: @Composable ColumnScope.() -> Unit,
) {
    Scaffold(
        topBar = {
            TopAppBar(
                title = { Text(title) },
                navigationIcon = {
                    TextButton(onClick = onBack) { Text(stringResource(R.string.action_back)) }
                },
                actions = actions,
            )
        },
    ) { padding ->
        Box(Modifier.fillMaxSize().padding(padding).imePadding(), contentAlignment = Alignment.TopCenter) {
            Column(
                modifier =
                    Modifier
                        .widthIn(max = 640.dp)
                        .verticalScroll(rememberScrollState())
                        .padding(horizontal = 24.dp, vertical = 16.dp),
                verticalArrangement = Arrangement.spacedBy(16.dp),
            ) { content() }
        }
    }
}

/** A full-width card for one entry of a list, its content in a column. */
@Composable
fun ListCard(content: @Composable ColumnScope.() -> Unit) {
    Card(Modifier.fillMaxWidth()) {
        Column(Modifier.padding(12.dp), verticalArrangement = Arrangement.spacedBy(4.dp), content = content)
    }
}

/** A full-width card for one entry of a list, its content in a row (icon, text, action). */
@Composable
fun ListRowCard(
    modifier: Modifier = Modifier,
    content: @Composable RowScope.() -> Unit,
) {
    Card(Modifier.fillMaxWidth().then(modifier)) {
        Row(
            Modifier.padding(12.dp),
            horizontalArrangement = Arrangement.spacedBy(12.dp),
            verticalAlignment = Alignment.CenterVertically,
            content = content,
        )
    }
}

@Composable
fun ErrorText(error: UiError?) {
    if (error != null) {
        Text(
            error.text(),
            color = MaterialTheme.colorScheme.error,
            modifier = Modifier.semantics { liveRegion = LiveRegionMode.Polite },
        )
    }
}

/** Primary action that turns into a loading indicator while [busy]. */
@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun BusyButton(
    text: String,
    busy: Boolean,
    onClick: () -> Unit,
) {
    Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
        if (busy) {
            LoadingIndicator()
        } else {
            Button(onClick = onClick, modifier = Modifier.fillMaxWidth()) { Text(text) }
        }
    }
}

/** Per-app language: follows the system until a language is picked. */
@Composable
fun LanguageMenu() {
    var open by remember { mutableStateOf(false) }
    val tags = BuildConfig.LANGUAGES
    val current = Locale.forLanguageTag(appLanguage()).language
    val name = { tag: String ->
        val locale = Locale.forLanguageTag(tag)
        locale.getDisplayName(locale).replaceFirstChar { it.titlecase(locale) }
    }
    Box {
        TextButton(onClick = { open = true }) {
            Text(stringResource(R.string.language_current, name(current)))
        }
        DropdownMenu(expanded = open, onDismissRequest = { open = false }) {
            DropdownMenuItem(
                text = { Text(stringResource(R.string.language_system)) },
                onClick = {
                    open = false
                    AppCompatDelegate.setApplicationLocales(LocaleListCompat.getEmptyLocaleList())
                },
            )
            tags.forEach { tag ->
                DropdownMenuItem(
                    text = { Text(name(tag)) },
                    onClick = {
                        open = false
                        AppCompatDelegate.setApplicationLocales(LocaleListCompat.forLanguageTags(tag))
                    },
                )
            }
        }
    }
}
