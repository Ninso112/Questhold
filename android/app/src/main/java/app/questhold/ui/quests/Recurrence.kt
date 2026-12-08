// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.quests

import androidx.compose.runtime.Composable
import androidx.compose.ui.res.pluralStringResource
import androidx.compose.ui.res.stringResource
import app.questhold.R
import app.questhold.ui.appLocale
import java.time.DayOfWeek
import java.time.format.TextStyle

enum class Freq { Daily, Weekly, Monthly }

/** The RRULE subset the server accepts: DAILY, WEEKLY with BYDAY, MONTHLY, INTERVAL 1–365. */
data class RepeatRule(
    val freq: Freq,
    val interval: Int = 1,
    val days: Set<DayOfWeek> = emptySet(),
) {
    fun toRrule(): String =
        buildList {
            add("FREQ=" + freq.name.uppercase())
            if (interval > 1) add("INTERVAL=$interval")
            if (freq == Freq.Weekly && days.isNotEmpty()) {
                add("BYDAY=" + DayOfWeek.entries.filter { it in days }.joinToString(",") { it.name.take(2) })
            }
        }.joinToString(";")

    companion object {
        const val MAX_INTERVAL = 365

        /** Null for anything outside the subset (the server never stores that). */
        fun parse(rrule: String): RepeatRule? {
            val parts =
                rrule
                    .removePrefix("RRULE:")
                    .split(';')
                    .filter { it.isNotBlank() }
                    .associate { it.substringBefore('=').uppercase() to it.substringAfter('=').uppercase() }
            val freq = Freq.entries.firstOrNull { it.name.uppercase() == parts["FREQ"] } ?: return null
            val interval = parts["INTERVAL"]?.toIntOrNull() ?: 1
            val days =
                parts["BYDAY"]
                    ?.split(',')
                    ?.mapNotNull { code -> DayOfWeek.entries.firstOrNull { it.name.startsWith(code) } }
                    ?.toSet()
                    .orEmpty()
            return RepeatRule(freq, interval, days)
        }
    }
}

/** "Every 2 weeks on Mon, Thu" in the app language. */
@Composable
fun describeRule(rrule: String): String {
    val rule = RepeatRule.parse(rrule) ?: return rrule
    val every =
        when (rule.freq) {
            Freq.Daily -> pluralStringResource(R.plurals.repeat_days, rule.interval, rule.interval)
            Freq.Weekly -> pluralStringResource(R.plurals.repeat_weeks, rule.interval, rule.interval)
            Freq.Monthly -> pluralStringResource(R.plurals.repeat_months, rule.interval, rule.interval)
        }
    if (rule.days.isEmpty()) return every
    val locale = appLocale()
    val days = DayOfWeek.entries.filter { it in rule.days }.joinToString { it.getDisplayName(TextStyle.SHORT, locale) }
    return stringResource(R.string.repeat_on_days, every, days)
}
