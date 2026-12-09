// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.theme

import android.content.Context
import android.os.Build
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.material3.ColorScheme
import androidx.compose.material3.ExperimentalMaterial3ExpressiveApi
import androidx.compose.material3.MaterialExpressiveTheme
import androidx.compose.material3.MotionScheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.core.content.edit
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.asStateFlow

// Fallback scheme for devices without dynamic color (Android < 12).
private val LightColors =
    lightColorScheme(
        primary = Color(0xFF65558F),
        secondary = Color(0xFF625B71),
        tertiary = Color(0xFF7E5260),
    )

private val DarkColors =
    darkColorScheme(
        primary = Color(0xFFCFBDFE),
        secondary = Color(0xFFCCC2DC),
        tertiary = Color(0xFFEFB8C8),
    )

/** Primary, its container, secondary and tertiary; light then dark. */
private class Palette(
    val light: List<Long>,
    val dark: List<Long>,
)

/** App themes unlocked by level (`Meta.unlocks.themes`). */
private val PALETTES =
    mapOf(
        "ember" to
            Palette(
                listOf(0xFFB3261E, 0xFFFFDAD5, 0xFF8C4A00, 0xFF795900),
                listOf(0xFFFFB4AB, 0xFF8C1D18, 0xFFFFB77C, 0xFFF2C14E),
            ),
        "forest" to
            Palette(
                listOf(0xFF2E6B30, 0xFFB1F2AB, 0xFF52634F, 0xFF39656B),
                listOf(0xFF96D78F, 0xFF14521B, 0xFFB9CCB3, 0xFFA1CED5),
            ),
        "ocean" to
            Palette(
                listOf(0xFF00629D, 0xFFCFE5FF, 0xFF526070, 0xFF00696E),
                listOf(0xFF99CBFF, 0xFF004A78, 0xFFBAC8DA, 0xFF6FD5DB),
            ),
        "royal" to
            Palette(
                listOf(0xFF6A3FB5, 0xFFEADDFF, 0xFF8D6E00, 0xFF7D5260),
                listOf(0xFFD2BCFF, 0xFF51229C, 0xFFE9C349, 0xFFEFB8C8),
            ),
        "starlight" to
            Palette(
                listOf(0xFF343DFF, 0xFFE0E0FF, 0xFF5B5D72, 0xFF8B4A62),
                listOf(0xFFBEC2FF, 0xFF0000EF, 0xFFC4C5DD, 0xFFFFB0CB),
            ),
    )

/** The theme the player picked, if any (stored on the device only). */
object AppTheme {
    private const val PREFS = "ui"
    private const val KEY = "theme"
    private val selected = MutableStateFlow<String?>(null)
    val current = selected.asStateFlow()
    val keys get() = PALETTES.keys

    fun init(context: Context) {
        selected.value = prefs(context).getString(KEY, null)
    }

    fun set(
        context: Context,
        key: String?,
    ) {
        prefs(context).edit { putString(KEY, key) }
        selected.value = key
    }

    private fun prefs(context: Context) = context.getSharedPreferences(PREFS, Context.MODE_PRIVATE)
}

private fun Palette.scheme(dark: Boolean): ColorScheme {
    val (primary, container, secondary, tertiary) = (if (dark) this.dark else light).map(::Color)
    return if (dark) {
        darkColorScheme(primary = primary, primaryContainer = container, secondary = secondary, tertiary = tertiary)
    } else {
        lightColorScheme(primary = primary, primaryContainer = container, secondary = secondary, tertiary = tertiary)
    }
}

@OptIn(ExperimentalMaterial3ExpressiveApi::class)
@Composable
fun QuestholdTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    dynamicColor: Boolean = true,
    content: @Composable () -> Unit,
) {
    val theme by AppTheme.current.collectAsState()
    val palette = theme?.let { PALETTES[it] }
    val colorScheme =
        when {
            palette != null -> palette.scheme(darkTheme)
            dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
                val context = LocalContext.current
                if (darkTheme) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
            }
            darkTheme -> DarkColors
            else -> LightColors
        }
    MaterialExpressiveTheme(
        colorScheme = colorScheme,
        motionScheme = MotionScheme.expressive(),
        content = content,
    )
}
