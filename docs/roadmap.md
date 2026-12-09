# Roadmap

What each version brought in short; the details are in the [changelog](../CHANGELOG.md). New
features come in minor versions, fixes in patch versions (see [CONTRIBUTING.md](../CONTRIBUTING.md#versions)).

## Shipped

### v0.1.0: the MVP and party play

- Quests with AI stories in a chosen narrative style, XP and levels, recurring quests with streaks,
  the party feed and the nightly chronicle.
- Heroes: profile pictures and portraits, classes, badges, unlocks by level.
- Gold: party rewards, bounties, streak shields, a shop and pets.
- Party play: the weekly boss, the party level, cursed quests, the weekly review, quest swaps and
  item drops.
- Android app with an offline cache, notifications (FCM or polling) and in-app updates;
  self-hosting installer, nightly and tagged releases.

### v0.1.1: operations

- Automatic server updates with backup and rollback, daily database backups (optionally to WebDAV).

### v0.1.2: household, adventure and clients

- Household: a shopping list, rooms, templates and a maintenance catalogue; quest steps, proof
  photos, dependencies and time windows; rest days.
- Adventure: seasons, the party campaign, guild orders, buildings, events and duels; talents,
  consumables, the wheel of fortune, pet abilities and the combo bonus.
- Praise (reactions with tips, thank-you cards), achievement stories, a private calendar link and
  kitchen board, monthly statistics.

### v0.2.0: cleanup

- An audit of code, performance, security, tests and balance ([audit](audit-2026-12.md)), and the
  cleanup it approved; balance fixes for gold bonuses, helpers, a daily soft cap, curses and pets.
- Game systems per party: admins switch optional systems on and off, new parties start from a
  profile ([ADR 0019](decisions/0019-feature-toggles.md)).
- The missing app screens: account, password reset, party administration, editing rewards and rooms.
- Tests for every game system, the balance limits, concurrency and the API contract; coverage in CI.

## Next

Not planned in detail yet; candidates from the audit and the cleanup:

- A repeatable gold sink, so gold does not pile up in long-running parties (audit B9).
- Encrypted backups.
- CodeQL for the Android app, once CodeQL supports the app's Kotlin version.
