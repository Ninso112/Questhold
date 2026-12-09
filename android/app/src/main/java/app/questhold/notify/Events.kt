// SPDX-FileCopyrightText: 2026 Questhold contributors
// SPDX-License-Identifier: GPL-3.0-or-later

package app.questhold.notify

import app.questhold.data.Activity
import app.questhold.data.Chronicle
import app.questhold.data.Me
import app.questhold.data.Quest
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.contentOrNull
import kotlinx.serialization.json.jsonPrimitive

/** What the device has already told the user about; kept in the cache between checks. */
@Serializable
data class NotifyState(
    /** `created_at` of the newest feed activity seen. */
    val feedSeen: String? = null,
    val chronicleSeen: String? = null,
    /** Open quests for this user (or everyone) that are already known. */
    val mine: Set<String> = emptySet(),
    /** Series of open quests: their next occurrence is not news. */
    val series: Set<String> = emptySet(),
    val initialized: Boolean = false,
)

sealed interface Event {
    data class Assigned(
        val quest: Quest,
    ) : Event

    data class Completed(
        val activity: Activity,
    ) : Event

    data class LevelUp(
        val activity: Activity,
    ) : Event

    data class ChronicleWritten(
        val chronicle: Chronicle,
    ) : Event

    /** Party play: a boss falls, someone took my swap offer, a reward was redeemed (for admins). */
    data class Party(
        val activity: Activity,
    ) : Event
}

/**
 * New events since [state], filtered by the user's settings. Pushes only say "something changed",
 * so push and polling both end up here, and nothing is shown twice. The first check only sets the
 * baseline.
 */
fun detect(
    me: Me,
    state: NotifyState,
    open: List<Quest>,
    feed: List<Activity>,
    chronicles: List<Chronicle>,
): Pair<List<Event>, NotifyState> {
    val mine = open.filter { it.assigneeId == null || it.assigneeId == me.userId }
    val next =
        NotifyState(
            feedSeen = (feed.map { it.createdAt } + listOfNotNull(state.feedSeen)).maxOrNull(),
            chronicleSeen = (chronicles.map { it.sortKey } + listOfNotNull(state.chronicleSeen)).maxOrNull(),
            mine = mine.map { it.id }.toSet(),
            series = open.mapNotNull { it.seriesId }.toSet(),
            initialized = true,
        )
    if (!state.initialized) return emptyList<Event>() to next

    val settings = me.notifications
    val events = mutableListOf<Event>()
    if (settings.questAssigned) {
        events +=
            mine
                .filter { it.id !in state.mine && it.createdBy != me.userId && it.seriesId !in state.series }
                .map(Event::Assigned)
    }
    events += feedEvents(me, feed.filter { state.feedSeen == null || it.createdAt > state.feedSeen }, feed)
    if (settings.chronicle) {
        events +=
            chronicles
                .filter { state.chronicleSeen == null || it.sortKey > state.chronicleSeen }
                .map(Event::ChronicleWritten)
    }
    return events to next
}

/** Others' completions and level-ups; my own level-up only when someone else completed the quest. */
private fun feedEvents(
    me: Me,
    fresh: List<Activity>,
    feed: List<Activity>,
): List<Event> {
    val completer = feed.filter { it.type == "quest_completed" }.associate { it.questId to it.actorId }
    return fresh.sortedBy { it.createdAt }.mapNotNull { activity ->
        val byOther = activity.actorId != me.userId
        when (activity.type) {
            "quest_completed" -> Event.Completed(activity).takeIf { byOther && me.notifications.questCompleted }
            "level_up" ->
                Event.LevelUp(activity).takeIf {
                    (byOther || completer[activity.questId] != me.userId) && me.notifications.levelUp
                }
            "boss_defeated" -> Event.Party(activity).takeIf { me.notifications.party }
            "quest_swapped" ->
                Event.Party(activity).takeIf {
                    me.notifications.party && activity.data["with_user_id"]?.jsonPrimitive?.contentOrNull == me.userId
                }
            "reward_redeemed" ->
                Event.Party(activity).takeIf {
                    byOther &&
                        me.partyRole == "admin" &&
                        me.notifications.party
                }
            else -> null
        }
    }
}
