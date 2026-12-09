// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import androidx.compose.runtime.staticCompositionLocalOf
import app.questhold.R
import app.questhold.data.Features

/** The party's game systems that are on; everything outside a party. */
val LocalFeatures = staticCompositionLocalOf { Features() }

/** An optional game system (ADR 0019), as the settings screen lists it. */
enum class Feature(
    val key: String,
    val title: Int,
    val description: Int,
    val isOn: (Features) -> Boolean,
    val needs: List<Feature> = emptyList(),
) {
    Gold("gold", R.string.feature_gold, R.string.feature_gold_desc, Features::gold),
    Boss("boss", R.string.feature_boss, R.string.feature_boss_desc, Features::boss),
    Curses("curses", R.string.feature_curses, R.string.feature_curses_desc, Features::curses),
    Swaps("swaps", R.string.feature_swaps, R.string.feature_swaps_desc, Features::swaps),
    Drops("drops", R.string.feature_drops, R.string.feature_drops_desc, Features::drops, listOf(Gold)),
    Pets("pets", R.string.feature_pets, R.string.feature_pets_desc, Features::pets, listOf(Gold)),
    Perks("perks", R.string.feature_perks, R.string.feature_perks_desc, Features::perks, listOf(Gold)),
    Duels("duels", R.string.feature_duels, R.string.feature_duels_desc, Features::duels, listOf(Gold)),
    Adventure(
        "adventure",
        R.string.feature_adventure,
        R.string.feature_adventure_desc,
        Features::adventure,
        listOf(Gold),
    ),
    Rooms("rooms", R.string.feature_rooms, R.string.feature_rooms_desc, Features::rooms),
    Shopping("shopping", R.string.feature_shopping, R.string.feature_shopping_desc, Features::shopping),
    Achievements(
        "achievements",
        R.string.feature_achievements,
        R.string.feature_achievements_desc,
        Features::achievements,
    ),
    Portraits("portraits", R.string.feature_portraits, R.string.feature_portraits_desc, Features::portraits),
    Chronicle("chronicle", R.string.feature_chronicle, R.string.feature_chronicle_desc, Features::chronicle),
}

fun Features.on(feature: Feature): Boolean = feature.isOn(this)

/** What else changes when `feature` is switched: what it needs (on) or what needs it (off). */
fun Feature.alsoSwitched(on: Boolean): List<Feature> = if (on) needs else Feature.entries.filter { this in it.needs }
