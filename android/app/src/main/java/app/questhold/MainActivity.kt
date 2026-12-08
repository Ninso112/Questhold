// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold

import android.os.Bundle
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.appcompat.app.AppCompatActivity
import app.questhold.ui.QuestholdRoot
import app.questhold.ui.theme.QuestholdTheme
import dagger.hilt.android.AndroidEntryPoint

// AppCompatActivity: per-app language on Android < 13 (AppCompatDelegate.setApplicationLocales).
@AndroidEntryPoint
class MainActivity : AppCompatActivity() {
    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()
        setContent {
            QuestholdTheme {
                QuestholdRoot()
            }
        }
    }
}
