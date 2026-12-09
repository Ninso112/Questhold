# 0016: Household: templates, steps, photos, rest days, shopping, maintenance, rooms, dependencies and time windows

Status: Accepted

## Context

Quests so far are single chores. A household also has chores made of several steps, chores that
follow each other, chores that only make sense at certain times, a shopping list, devices that
need care now and then, and weeks in which someone is away or ill. All of this should fit the
existing quest, XP and gold rules instead of adding a second game beside them.

## Decision

- **Templates.** A party saves quests it creates often (title, description, difficulty, room,
  steps). Creating from a template fills the new-quest form; the template itself is not linked to
  the quests made from it.
- **Maintenance catalogue.** A fixed list in the server (descale the kettle, clean the washing
  machine filter, test the smoke alarms, …) with a suggested difficulty and rule, translated by
  the server. Picking one fills the new-quest form as a recurring quest.
- **Steps.** A quest may have up to 20 steps, checked by any member (unchecking only by whoever
  checked). It is completed as before, once all steps are checked (`steps_open` otherwise). The XP
  is shared by the steps: everyone who checked steps gets the quest's XP times their share of the
  steps (at least 1), the completer as `completed`, the others as `helped`; helpers named at
  completion still get the full XP. Steps can be changed until the first one is checked.
- **Photo proof.** Before completing, a member may add one photo (JPEG or PNG, 1 MiB) to an open
  quest; it is shown in the quest and the feed to the party. Completing a quest with a photo gives
  the completer 10 % more XP and gold (at least 1). Deleting the quest deletes the photo.
- **Rest days.** A member enters a holiday or sick leave (from, until; at most 60 days, not in the
  past). Rest days count for their day streak like a shield, without using one, and quests
  assigned to someone resting are not cursed. The rest can be ended early; past rest days stay.
- **Shopping list.** One list per party. Checking an item gives the checker 2 XP once per item
  (an `errand` award without a quest), at most 20 such XP per member and day. Errand XP counts for
  the member's level and gold (1 per item), not for the party level, the boss, deeds or the
  chronicle. Checked items can be cleared.
- **Rooms.** A party names its rooms (with an emoji); quests may belong to one. The room map shows
  how long ago a quest in each room was completed: tidy (up to 2 days), dusty (up to 6),
  overgrown (up to 13), wild (longer, or never since the room was added).
- **Dependent quests.** A quest may wait for another open quest of the party (`blocked_by`). It is
  left out of the open list until that one is completed, and cannot be completed before.
- **Time windows.** A quest may be shown only at certain times of day and on certain weekdays (party
  time zone). The server says whether a quest is in its window now (`in_window`); the app hides
  the others unless asked. Completing outside the window is allowed.

## Consequences

- Migration `0009_household`: `quest_templates`, `rooms`, `quest_steps`, `quest_photos`, `rests`,
  `shopping_items`; quest columns `room_id`, `blocked_by`, `window_start`, `window_end`,
  `window_days`; `xp_awards.quest_id` becomes nullable with the new reason `errand`.
- `users.xp` stays the sum of all of a user's `xp_awards`; party sums keep joining quests, so errand
  XP stays out of them.
