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

The member who completes a quest receives the full reward; every helper they name gets 50 % of the
base XP (at least 1), or their share of the quest's steps if that is more
(see [ADR 0005](decisions/0005-quest-completion-and-helpers.md)).

The first 600 quest XP of a member's day pay in full, everything beyond pays 25 % (at least 1), and
the gold of that award shrinks alike. The day is the party's local day. Honest households rarely
reach it; it keeps self-made epic quests from paying without end.

## Sources and sinks at a glance

Every way XP and gold come in or go out (the balance table of the
[audit](audit-2026-12.md#6-game-balance), with its fixes B1–B5). Gold only exists while the party
plays with gold ([ADR 0019](decisions/0019-feature-toggles.md)).

| Kind | Source / sink | Value | Limit |
|------|---------------|-------|-------|
| XP + gold | Quest completion | trivial 10, easy 20, medium 40, hard 80, epic 175 (AI adjusts within the range) | 600 XP a day in full, 25 % beyond |
| XP + gold | Helper named at completion | 50 % of the base XP (at least 1) or their share of the steps, gold alike | 20 helpers |
| XP + gold | Cursed quest | +50 %, not for the quest's creator | 3 days past the due date (or creation) |
| XP | Proof photo | +10 % (at least 1) | completer only |
| XP, gold | Completion bonus | see [Adventure](#adventure); gold from the award before the XP bonus | +100 % each |
| XP + gold | Shopping item checked | 2 XP, 1 gold | 20 XP a member and day |
| gold | Boss defeated | max(25, HP ÷ (5 × members)) each | once a week |
| gold | Season tiers, campaign chapters, guild orders | see [Adventure](#adventure) | per season / chapter / week |
| gold + misc | Wheel of fortune | see [Adventure](#adventure) | once a day after one deed |
| gold | Duplicate item drop | 20 / 50 / 120 / 300 by rarity | drop chance |
| transfer | Bounties, tips, duels | 1–10 000; 1–50 a tip, 100 an entry; stake 0–500 | zero-sum |
| sink | Party rewards | set by the admins | the open-ended sink |
| sink | Shields, pet food, shop items, consumables, talent reset, buildings | see [Gold](#gold) | mostly one-off |

The pet's species is fixed once adopted.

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

## Gold

Gold is spent; XP never is. Every XP award also pays its amount in gold. A cursed quest pays
50 % more XP and gold. A proof photo adds 10 % XP for the completer (at least 1). A checked shopping
item pays 2 XP and 1 gold, up to 20 XP per member and day. Prices:

| What                         | Gold                     |
|------------------------------|--------------------------|
| Party reward                 | set by the admins        |
| Bounty                       | any amount, 1 to 10 000  |
| Streak shield (max. 3 held)  | 150                      |
| Pet food (2 days, max. 7)    | 30                       |
| Shop items                   | see `GET /items`         |
| Consumables                  | 50 to 80, see `GET /items` |
| Talent reset                 | 200                      |
| Building level n             | 500 × n, given by anyone |

Shop prices (not rewards, bounties or buildings) fall with the thrift talent (−5 % per rank), a fox
and the wandering merchant (−30 %), by at most 50 %.

## Unlocks

| Level | Unlock |
|-------|--------|
| 3     | theme `ember` |
| 5     | frame `bronze`, epithet |
| 8     | theme `forest` |
| 10    | frame `silver`, one free streak shield per week |
| 12    | theme `ocean`, quest style |
| 15    | frame `gold` |
| 17    | theme `royal` |
| 20    | frame `emerald` |
| 23    | theme `starlight` |
| 30    | frame `arcane` |
| 40    | frame `mythic` |

## Badges

| Key          | Earned for |
|--------------|------------|
| `first_quest`| the first completed quest |
| `quests_10`, `quests_50`, `quests_100`, `quests_500` | that many completed quests |
| `helper_10`  | helping with 10 quests |
| `epic_1`, `epic_10` | 1 and 10 completed epic quests |
| `days_7`, `days_30` | a day streak of 7 and 30 days |
| `boss_slayer`| damage dealt to a defeated boss |
| `collector_10` | 10 different items |

## Party

- **Party level:** `level_for_xp(party XP ÷ 3)`, where party XP is every XP the party's quests
  awarded. Titles: 1–2 `camp`, 3–5 `hut`, 6–9 `cottage`, 10–14 `manor`, 15–19 `keep`,
  20–29 `castle`, 30+ `citadel`. Banners unlock at party levels 2, 5, 10, 15, 20 and 30.
- **Boss:** hit points = max(150 × members, 80 % of the average weekly XP of the last four weeks).
  Reward per member when defeated: max(25, hit points ÷ (5 × members)) gold.
- **Cursed quest:** open and unclaimed 3 days past its due date (past its creation without one).
  Its creator gets no curse bonus when they complete or help with it.

## Characters

- **Class** from the deeds of the last 60 days: the leading category with at least 5 deeds and 40 %
  share. `kitchen` → `alchemist`, `cleaning` → `paladin`, `laundry` → `weaver`, `garden` →
  `druid`, `shopping` → `merchant`, `repairs` → `artificer`, `care` → `cleric`, `paperwork` →
  `scribe`; otherwise `adventurer`.
- **Item drops** for the completer: trivial 1 %, easy 3 %, medium 6 %, hard 12 %, epic 30 %,
  +10 points for cursed quests. Rarity: common 60 %, rare 28 %, epic 10 %, legendary 2 % (legendary
  only from epic quests, otherwise epic). An owned item pays its value: common 20, rare 50,
  epic 120, legendary 300 gold.
- **Pet stage** by the owner's level: 1–4 `baby`, 5–14 `young`, 15–29 `adult`, 30+ `legendary`.
  **Mood** by days since the party's last completed quest: 0–1 `happy`, 2–3 `content`, 4–6 `sad`,
  7+ `neglected`; fed, it is one step better.

## Adventure

The numbers of [ADR 0017](decisions/0017-adventure.md). The values on this page live in
`server/src/game.rs` (item drops and item values in `items.rs`); a test checks the page against them.

- **Completion bonus** for the completer, at most +100 % XP and +100 % gold: combo +5 % XP per
  completion in the last 2 hours (max. 5), talents (diligence +2 % XP, fortune +4 % gold per rank),
  library +2 % XP and tavern +3 % gold per level, the pet (dog XP, cat gold +5 % per power),
  consumables (XP potion +50 % XP, gold charm +50 % gold), events (blessing +50 % XP, golden hour
  +100 % gold). The two are separate: gold is the award before any XP bonus, plus the gold bonus.
- **Drop chance** plus: luck talent 3 points per rank, owl 3 per power, lucky clover 20, meteor
  shower 15.
- **Pet power**: young 1, adult 2, legendary 3, only while content or happy. Dragon +10 % boss
  damage, turtle +1 hour combo window, fox −5 % prices per power.
- **Talent points**: level − 1. Ranks: diligence 5, fortune 5, luck 3, thrift 3.
- **Wheel**: 10 gold 30 %, 25 gold 25 %, 50 gold 10 %, 100 gold 3 %, shield 7 %, consumable 15 %,
  item 10 %. A shield when three are held pays 50 gold instead; one wheel item in 4 is rare.
- **Season tiers** per member: bronze 300 XP (50 gold each), silver 1000 (150), gold 2500 (400).
- **Campaign chapter**: 400 XP per member, 100 gold each.
- **Guild orders**: quests 5 per member, hard or epic 2 per member, otherwise 3; 60 gold each.
- **Buildings**: library and tavern up to 5, watchtower up to 2 (a day later curse per level).
- **Events**: on average every two days; blessing 2 h, golden hour 1 h, meteor shower and
  wandering merchant a day. Events and the nightly chronicle pause in a party where nobody has opened
  the app for 30 days.
- **Duels**: stake 0–500, 1–7 days. **Tips**: 1–50 per tip, 100 per entry. **Thank-you cards**: 10
  a day.
