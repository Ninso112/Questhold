# Game mechanics

The rules live in `server/src/game.rs`; keep this page in sync with it.

## XP per quest

The creator picks a difficulty. The quest's XP reward starts at the default and may later be
adjusted by the AI storyteller, but the server always clamps it into the range.

| Difficulty | Min | Default | Max |
|------------|-----|---------|-----|
| trivial    | 5   | 10      | 15  |
| easy       | 10  | 20      | 30  |
| medium     | 25  | 40      | 60  |
| hard       | 50  | 80      | 120 |
| epic       | 100 | 175     | 250 |

The member who completes a quest and every helper they name each receive the full reward
(see [ADR 0005](decisions/0005-quest-completion-and-helpers.md)).

## Levels

Total XP needed to reach a level:

    xp_for_level(level) = round(100 × (level − 1)^1.5)

| Level | Total XP | Level | Total XP |
|-------|----------|-------|----------|
| 1     | 0        | 10    | 2 700    |
| 2     | 100      | 15    | 5 238    |
| 3     | 283      | 20    | 8 282    |
| 5     | 800      | 30    | 15 617   |

A household earning around 100 XP per person and day reaches level 10 in about a month and
level 20 in about three months; later levels take noticeably longer.

Level and title are derived from total XP and never stored, so the curve can be tuned
without a migration.

## Titles

Titles are translation keys; clients show the localized name.

| Levels | Key          |
|--------|--------------|
| 1–2    | `novice`     |
| 3–4    | `apprentice` |
| 5–7    | `squire`     |
| 8–11   | `adventurer` |
| 12–16  | `knight`     |
| 17–22  | `champion`   |
| 23–29  | `hero`       |
| 30–39  | `legend`     |
| 40+    | `mythic`     |
