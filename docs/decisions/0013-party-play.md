# 0013: Party play: bosses, party level, streak shields, cursed quests, weekly review, swaps

Status: Accepted

## Context

Chores are shared work. Besides personal progress ([ADR 0012](0012-heroes.md)) the party should
have goals it reaches together, a reason to pick up the chores nobody wants, and a way to trade
chores fairly. Everything here runs on the existing scheduler (once a minute) and stays optional
for the AI: without it, templates fill in.

## Decision

- **Weekly boss.** Every party faces one boss per ISO week (Monday to Sunday, party time zone),
  created when it is first needed. Its hit points follow the party's recent effort: 80 % of the
  average weekly XP of the last four weeks, at least 150 per member. Every XP award of the week
  deals its amount as damage. Defeated before the week ends, every member gets gold
  (hit points ÷ (5 × members), at least 25), the feed shows `boss_defeated` and members get a
  `party` notification. An undefeated boss simply escapes when the week ends. Name, description
  and defeat text are written by the AI in the party's style, in every language spoken in the
  party with one request; templates otherwise.
- **Party level.** Derived from all XP the party's quests ever awarded (the same curve on a third
  of it), with a title (`camp` … `citadel`) and banners for the party view unlocked by it. A new
  party level appears in the feed (`party_level_up`).
- **Day streaks and shields.** A member's day streak counts party-local days with at least one
  completed or helped quest. A shield covers a missed day: from level 10 one is free per ISO week;
  more can be bought for gold and held (at most three). After each local midnight the scheduler
  spends a shield for every member whose streak would break, the free one first
  (`shield_uses`, so it happens once).
- **Cursed quests.** An open quest that nobody has claimed for three days becomes cursed: it
  appears in the feed (`quest_cursed`), its story is retold more dramatically, and completing it
  awards 50 % more XP (and gold). The curse is lifted only by completing the quest. *Amended in
  v0.2.0 (audit B4): the three days count from the due date (from creation without one), and the
  quest's creator gets no curse bonus, so letting your own quests rot does not pay.*
- **Weekly review.** On Sunday, together with the nightly chronicle, the AI writes a review of the
  week: the heroes' XP, who helped most, the chore that waited longest, the boss. It is stored per
  party, week and language and listed with the chronicles (`kind: week`).
- **Quest swaps.** A member offers another member a trade: one of their own open quests (assigned
  to them, or claimed) for one of the other's. The other accepts or declines; the offerer can
  withdraw it. On acceptance both quests change hands, checked again in that moment, and the feed
  shows `quest_swapped`. The offer reaches the other member as a `party` notification.

## Consequences

- Migration `0006_party_play`: `bosses`, `shield_uses`, `weekly_reviews`, `swaps`, columns
  `users.shields`, `quests.cursed_at`, `parties.streak_day`.
- The chronicle list merges daily chronicles and weekly reviews; its cursor is no longer a bare
  date.
- Boss damage is stored on the boss row and updated in the completion transaction, so a boss is
  never defeated twice.
