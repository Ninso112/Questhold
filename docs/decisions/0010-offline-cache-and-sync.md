# 0010: Offline cache and sync on Android

- Status: Accepted
- Date: 2026-12-08

## Context

Chores happen where the Wi-Fi is weak: in the cellar, the garden, the car. The quest log must
open without a connection, and completing a quest must not fail just because the phone is offline.

## Decision

- **Room cache of server responses.** Quests are stored one row each (status and a sort key as
  columns, the quest as JSON); profile, party, feed and chronicles as one JSON entry per key. The
  screens read only from the cache; a refresh replaces it with the server's state. Storing the
  JSON keeps the cache in step with the API without a second schema to migrate.
- **Only completion works offline.** Completing a quest without a connection marks it completed
  locally, queues it in `pending_completions` and schedules a WorkManager job that runs once the
  network is back (exponential backoff). Creating, editing and deleting quests need a connection:
  they would need conflict handling that a household app does not justify.
- **The server decides.** The queued completion is sent as usual. If the server refuses it, for
  example because someone else completed the quest first, the queued entry is dropped and the next
  refresh shows the server's state. Completion is idempotent for the completer, so a retry after a
  lost response gives no XP twice.
- **XP while offline** shows the quest's reward; the confirmed awards arrive with the next refresh.
- **Sign-out and server changes clear the cache**, including the queue.

## Consequences

- The quest log, profile, feed and chronicle open offline with the last known state.
- A completion made offline can still be refused later; the player then sees the quest as
  completed by the other person.
- Changing the cache schema needs a Room migration from then on; `pending_completions` holds
  unsent user actions and must never be dropped by a destructive migration.
