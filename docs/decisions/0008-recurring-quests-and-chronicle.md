# 0008: Recurring quests and nightly chronicle

- Status: Accepted
- Date: 2026-12-08

## Context

Households repeat most chores. The roadmap asks for RFC 5545 RRULEs, streaks, time-zone correct
occurrences and a nightly AI chronicle that runs at most once per party and day.

## Decision

- **Own RRULE subset** (`server/src/recurrence.rs`): `FREQ=DAILY|WEEKLY|MONTHLY`, `INTERVAL`,
  `BYDAY` for weekly rules. Rules work on local dates; the time of day and DST are applied when a
  date becomes `due_at`. No RRULE crate: the subset is about 150 lines with tests, and a full
  RFC 5545 engine would accept rules the apps cannot show or edit.
- **Monthly on the 29th–31st falls on the month's last day.** RFC 5545 skips months without that
  day; for "pay the rent on the 31st" that is never what people mean.
- **One open occurrence per series.** Completing it creates the next one at once (copying title,
  assignee and story, so no AI request per occurrence) and grows the streak. If it is still open
  when a later occurrence is due, it moves to the latest due date instead of piling up overdue
  copies, and the streak drops to 0. This also catches up after server downtime.
- **The series is anchored at the current due date**: moving the date of an occurrence moves the
  series; ending it keeps the quest as a one-off; deleting the current occurrence ends it.
- **Scheduler**: one Tokio task, once a minute, moves overdue occurrences and writes due chronicles.
  Both jobs take `now` as a parameter, so tests drive them without waiting.
- **Chronicle idempotency** through the primary key `(party_id, day, locale)`: the job writes only
  the languages that have no row for today. A restart during chronicle time therefore writes what
  is missing and nothing twice. A day missed entirely (server down all evening) is not written
  later. Empty days are either encouraged or stored as `skipped`.
- The chronicle uses the same prompt structure as stories (`server/prompts/chronicle.v1.md`), the
  party's narrative style, the AI limits and Fluent templates as fallback.

## Consequences

- Rules outside the subset (`COUNT`, `UNTIL`, `BYMONTHDAY`, yearly) are rejected with a validation
  error; adding one means extending `Rule` and its tests.
- The scheduler scans all open series occurrences each minute; fine for household-sized servers.
