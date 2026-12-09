// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.ui.feed

import android.content.res.Resources
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.FilterChip
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.res.stringResource
import androidx.compose.ui.unit.dp
import app.questhold.R
import app.questhold.data.Activity
import app.questhold.ui.LocalFeatures
import app.questhold.ui.adventure.buildingName
import app.questhold.ui.adventure.eventName
import app.questhold.ui.adventure.tierName
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.intOrNull
import kotlinx.serialization.json.jsonPrimitive

val REACTIONS = listOf("👏", "🔥", "💪", "❤️", "⭐")
val THANKS_EMOJI = listOf("💐", "🙏", "🏆", "🍰", "🌟")
const val TIP = 5
const val MAX_TIPS = 100
const val MAX_THANKS = 200

/** Emoji with their counts; tapping one sets the reader's own, the coin gives the actor a tip. */
@Composable
fun Reactions(
    activity: Activity,
    myId: String,
    gold: Int,
    react: (emoji: String, tip: Int) -> Unit,
) {
    val mine = activity.reactions.firstOrNull { it.userId == myId }
    val own = activity.actorId == myId
    val tips = activity.reactions.sumOf { it.tip }
    FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
        REACTIONS.forEach { emoji ->
            val count = activity.reactions.count { it.emoji == emoji }
            FilterChip(
                selected = mine?.emoji == emoji,
                onClick = { react(emoji, 0) },
                enabled = !own,
                label = { Text(if (count > 0) "$emoji $count" else emoji) },
            )
        }
        val gold = gold.takeIf { LocalFeatures.current.gold }
        if (activity.actorId != null && !own && gold != null) {
            FilterChip(
                selected = false,
                onClick = { react(mine?.emoji ?: REACTIONS[0], TIP) },
                enabled = gold >= TIP && (mine?.tip ?: 0) + TIP <= MAX_TIPS,
                label = { Text(stringResource(R.string.reaction_tip, TIP)) },
            )
        }
        if (tips > 0 && gold != null) Text(stringResource(R.string.reaction_tips, tips))
    }
}

/** A thank-you card to another member. */
@Composable
fun ThanksDialog(
    members: Map<String, String>,
    send: (to: String, emoji: String, message: String) -> Unit,
    onDismiss: () -> Unit,
) {
    var to by remember { mutableStateOf(members.keys.firstOrNull()) }
    var emoji by remember { mutableStateOf(THANKS_EMOJI[0]) }
    var message by remember { mutableStateOf("") }
    AlertDialog(
        onDismissRequest = onDismiss,
        title = { Text(stringResource(R.string.thanks_title)) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    members.forEach { (id, name) ->
                        FilterChip(selected = to == id, onClick = { to = id }, label = { Text(name) })
                    }
                }
                FlowRow(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                    THANKS_EMOJI.forEach { e ->
                        FilterChip(selected = emoji == e, onClick = { emoji = e }, label = { Text(e) })
                    }
                }
                OutlinedTextField(
                    value = message,
                    onValueChange = { message = it.take(MAX_THANKS) },
                    label = { Text(stringResource(R.string.thanks_message)) },
                )
            }
        },
        confirmButton = {
            TextButton(
                onClick = { to?.let { send(it, emoji, message.trim()) } },
                enabled = to != null && message.isNotBlank(),
            ) { Text(stringResource(R.string.thanks_send)) }
        },
        dismissButton = { TextButton(onClick = onDismiss) { Text(stringResource(R.string.action_cancel)) } },
    )
}

private fun JsonObject.text(key: String) = this[key]?.jsonPrimitive?.contentOrNull

private fun JsonObject.number(key: String) = this[key]?.jsonPrimitive?.intOrNull ?: 0

/** Adventure entries of the feed (ADR 0017). */
fun Resources.adventureEvent(
    type: String,
    data: JsonObject,
    names: Map<String, String>,
    actor: String,
): String? {
    val name = { key: String -> data.text(key)?.let(names::get) ?: getString(R.string.feed_someone) }
    return when (type) {
        "chapter_completed" -> getString(R.string.feed_chapter_completed, data.number("chapter"), data.number("reward"))
        "event_started" -> getString(R.string.feed_event_started, getString(eventName(data.text("kind").orEmpty())))
        "duel_started" -> getString(R.string.feed_duel_started, actor, name("opponent_id"), data.number("stake"))
        "duel_ended" ->
            if (data.text("winner_id") == null) {
                getString(R.string.feed_duel_draw)
            } else {
                getString(R.string.feed_duel_ended, name("winner_id"), name("loser_id"), data.number("pot"))
            }
        "thanks" ->
            getString(
                R.string.feed_thanks,
                actor,
                name("to"),
                data.text("emoji").orEmpty(),
                data.text("message").orEmpty(),
            )
        "order_fulfilled" -> getString(R.string.feed_order_fulfilled, data.number("reward"))
        "season_tier" ->
            getString(
                R.string.feed_season_tier,
                getString(tierName(data.text("tier").orEmpty())),
                data.number("reward"),
            )
        "building_raised" ->
            getString(
                R.string.feed_building_raised,
                actor,
                getString(buildingName(data.text("key").orEmpty())),
                data.number("level"),
            )
        else -> null
    }
}
