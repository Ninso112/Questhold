// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui

import androidx.annotation.StringRes
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import app.questhold.R
import app.questhold.data.LevelUnlock

/** Avatar frames unlocked by level (`Meta.unlocks.frames`). */
private val FRAMES: Map<String, Brush> =
    mapOf(
        "bronze" to SolidColor(Color(0xFFCD7F32)),
        "silver" to SolidColor(Color(0xFFB8BEC6)),
        "gold" to SolidColor(Color(0xFFFFC72C)),
        "emerald" to SolidColor(Color(0xFF2EB872)),
        "arcane" to Brush.sweepGradient(listOf(Color(0xFF7B4DFF), Color(0xFF3FC5F0), Color(0xFF7B4DFF))),
        "mythic" to
            Brush.sweepGradient(
                listOf(Color(0xFFFF5F6D), Color(0xFFFFC371), Color(0xFF47E5BC), Color(0xFF7B4DFF), Color(0xFFFF5F6D)),
            ),
    )

fun frameBrush(frame: String?): Brush? = frame?.let(FRAMES::get)

@StringRes
fun partyTitleName(key: String): Int =
    when (key) {
        "hut" -> R.string.party_title_hut
        "cottage" -> R.string.party_title_cottage
        "manor" -> R.string.party_title_manor
        "keep" -> R.string.party_title_keep
        "castle" -> R.string.party_title_castle
        "citadel" -> R.string.party_title_citadel
        else -> R.string.party_title_camp
    }

/** Party banners by party level; the newest one unlocked is shown. */
val BANNERS =
    mapOf(
        "pennant" to "🚩",
        "shield" to "🛡️",
        "tower" to "🗼",
        "dragon" to "🐉",
        "crown" to "👑",
        "phoenix" to "🔥",
    )

fun bannerFor(
    level: Int,
    unlocks: List<LevelUnlock>,
): String? =
    unlocks
        .filter { it.level <= level }
        .maxByOrNull { it.level }
        ?.let { BANNERS[it.key] }

@StringRes
fun classTitle(key: String): Int =
    when (key) {
        "alchemist" -> R.string.class_alchemist
        "paladin" -> R.string.class_paladin
        "weaver" -> R.string.class_weaver
        "druid" -> R.string.class_druid
        "merchant" -> R.string.class_merchant
        "artificer" -> R.string.class_artificer
        "cleric" -> R.string.class_cleric
        "scribe" -> R.string.class_scribe
        else -> R.string.class_adventurer
    }

@StringRes
fun badgeName(key: String): Int =
    when (key) {
        "first_quest" -> R.string.badge_first_quest
        "quests_10" -> R.string.badge_quests_10
        "quests_50" -> R.string.badge_quests_50
        "quests_100" -> R.string.badge_quests_100
        "quests_500" -> R.string.badge_quests_500
        "helper_10" -> R.string.badge_helper_10
        "epic_1" -> R.string.badge_epic_1
        "epic_10" -> R.string.badge_epic_10
        "days_7" -> R.string.badge_days_7
        "days_30" -> R.string.badge_days_30
        "boss_slayer" -> R.string.badge_boss_slayer
        "collector_10" -> R.string.badge_collector_10
        else -> R.string.badge_unknown
    }

@StringRes
fun badgeStory(key: String): Int =
    when (key) {
        "first_quest" -> R.string.badge_first_quest_story
        "quests_10" -> R.string.badge_quests_10_story
        "quests_50" -> R.string.badge_quests_50_story
        "quests_100" -> R.string.badge_quests_100_story
        "quests_500" -> R.string.badge_quests_500_story
        "helper_10" -> R.string.badge_helper_10_story
        "epic_1" -> R.string.badge_epic_1_story
        "epic_10" -> R.string.badge_epic_10_story
        "days_7" -> R.string.badge_days_7_story
        "days_30" -> R.string.badge_days_30_story
        "boss_slayer" -> R.string.badge_boss_slayer_story
        "collector_10" -> R.string.badge_collector_10_story
        else -> R.string.badge_unknown_story
    }

@StringRes
fun frameName(key: String): Int =
    when (key) {
        "bronze" -> R.string.frame_bronze
        "silver" -> R.string.frame_silver
        "gold" -> R.string.frame_gold
        "emerald" -> R.string.frame_emerald
        "arcane" -> R.string.frame_arcane
        else -> R.string.frame_mythic
    }

@StringRes
fun petMood(mood: String): Int =
    when (mood) {
        "neglected" -> R.string.pet_mood_neglected
        "sad" -> R.string.pet_mood_sad
        "happy" -> R.string.pet_mood_happy
        else -> R.string.pet_mood_content
    }

@StringRes
fun petStage(stage: String): Int =
    when (stage) {
        "young" -> R.string.pet_stage_young
        "adult" -> R.string.pet_stage_adult
        "legendary" -> R.string.pet_stage_legendary
        else -> R.string.pet_stage_baby
    }

val PET_EMOJI = mapOf("cat" to "🐈", "dog" to "🐕", "dragon" to "🐉", "owl" to "🦉", "fox" to "🦊", "turtle" to "🐢")

@StringRes
fun difficultyName(difficulty: String): Int =
    when (difficulty) {
        "trivial" -> R.string.difficulty_trivial
        "easy" -> R.string.difficulty_easy
        "hard" -> R.string.difficulty_hard
        "epic" -> R.string.difficulty_epic
        else -> R.string.difficulty_medium
    }

@StringRes
fun titleName(titleKey: String): Int =
    when (titleKey) {
        "apprentice" -> R.string.title_apprentice
        "squire" -> R.string.title_squire
        "adventurer" -> R.string.title_adventurer
        "knight" -> R.string.title_knight
        "champion" -> R.string.title_champion
        "hero" -> R.string.title_hero
        "legend" -> R.string.title_legend
        "mythic" -> R.string.title_mythic
        else -> R.string.title_novice
    }
