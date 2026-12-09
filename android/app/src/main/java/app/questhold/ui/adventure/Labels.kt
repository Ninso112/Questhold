// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.adventure

import app.questhold.R

/** String resources for the server's adventure keys (ADR 0017). */
fun seasonName(name: String) =
    when (name) {
        "spring" -> R.string.season_spring
        "summer" -> R.string.season_summer
        "autumn" -> R.string.season_autumn
        else -> R.string.season_winter
    }

fun tierName(tier: String) =
    when (tier) {
        "bronze" -> R.string.tier_bronze
        "silver" -> R.string.tier_silver
        else -> R.string.tier_gold
    }

fun orderText(key: String) =
    when (key) {
        "quests" -> R.string.order_quests
        "hard" -> R.string.order_hard
        "helped" -> R.string.order_helped
        "rooms" -> R.string.order_rooms
        "kitchen" -> R.string.order_kitchen
        "cleaning" -> R.string.order_cleaning
        "laundry" -> R.string.order_laundry
        else -> R.string.order_garden
    }

fun buildingName(key: String) =
    when (key) {
        "library" -> R.string.building_library
        "tavern" -> R.string.building_tavern
        else -> R.string.building_watchtower
    }

fun buildingEffect(key: String) =
    when (key) {
        "library" -> R.string.building_library_effect
        "tavern" -> R.string.building_tavern_effect
        else -> R.string.building_watchtower_effect
    }

fun eventName(kind: String) =
    when (kind) {
        "blessing" -> R.string.event_blessing
        "golden_hour" -> R.string.event_golden_hour
        "meteor_shower" -> R.string.event_meteor_shower
        else -> R.string.event_wandering_merchant
    }

fun eventEffect(kind: String) =
    when (kind) {
        "blessing" -> R.string.event_blessing_effect
        "golden_hour" -> R.string.event_golden_hour_effect
        "meteor_shower" -> R.string.event_meteor_shower_effect
        else -> R.string.event_wandering_merchant_effect
    }
