# 0017: Adventure: perks, party goals, duels and praise

Status: Accepted

## Context

Members asked for more game around the chores: seasons, achievements that tell a story, a party
campaign, duels, a wheel of fortune, equipment with effects that is used up, a talent tree, party
buildings, weekly guild orders, combo bonuses, rare events, pet abilities, thank-you cards and
reactions with a gold tip. Unlike [ADR 0014](0014-character.md) some of these change XP and gold.
Everything stays a bonus: nothing here takes XP away, and chores never get harder.

## Decision

### Bonuses on completion

A completion gives the **completer** a bonus in percent on their XP share and on its gold; helpers
keep the plain amounts. The bonus is the sum of these sources, at most +100 % XP and +100 % gold:

| Source | XP | Gold | Other |
| --- | --- | --- | --- |
| Combo: each of the completer's completions in the last 2 hours (at most 5) | +5 % | | |
| Talent `diligence` per rank (max 5) | +2 % | | |
| Talent `fortune` per rank (max 5) | | +4 % | |
| Talent `luck` per rank (max 3) | | | +3 points drop chance |
| Talent `thrift` per rank (max 3) | | | −5 % shop prices |
| Building `library` per level (max 5) | +2 % | | |
| Building `tavern` per level (max 5) | | +3 % | |
| Building `watchtower` per level (max 2) | | | quests are cursed a day later |
| Pet (content or happy), per step: young 1, adult 2, legendary 3 | dog +5 % | cat +5 % | owl +3 drop points, fox −5 % prices, dragon +10 % boss damage, turtle +1 hour combo window |
| Consumable `xp_potion` | +50 % | | used up |
| Consumable `gold_charm` | | +50 % | used up |
| Consumable `lucky_clover` | | | +20 drop points, used up |
| Event `blessing` (2 hours) | +50 % | | |
| Event `golden_hour` (1 hour) | | +100 % | |
| Event `meteor_shower` (a day) | | | +15 drop points |
| Event `wandering_merchant` (a day) | | | −30 % shop prices |

Shop prices (items, shields, pet food, consumables) fall by at most 50 %. The completion answer
lists the sources (`bonuses`); it is not stored, so a repeated completion answer has none.

### Personal

- **Talents.** One talent point per level above 1. Raising a talent costs a point; resetting all
  talents costs 200 gold.
- **Consumables.** Bought with gold and kept in a count. Using one makes it active; it is used up
  by the member's next completion. At most one of each kind is active.
- **Wheel of fortune.** Once a party-local day, after at least one completed or helped quest that
  day, a member spins: 10, 25, 50 or 100 gold, a shield (50 gold at the limit), a consumable, or an
  item from the drop pool (common or rare).
- **Achievements with a story.** Each badge ([ADR 0012](0012-heroes.md)) has a short legend the
  app shows once it is earned. The texts ship with the app; no AI.

### Party goals

- **Seasons** follow the meteorological seasons in the party's time zone (winter is December to
  February). The party's quest XP of the season reaches tiers at 300, 1000 and 2500 XP per
  member; each tier pays every member 50, 150 or 400 gold once.
- **Campaign.** A never-ending story in chapters. Each chapter needs 400 XP per member from quests;
  the rest carries into the next one. A finished chapter pays every member 100 gold, appears in the
  feed (`chapter_completed`), and the AI writes the next chapter's title and text in the party's
  style, in every language spoken in the party with one request; templates otherwise.
- **Guild orders.** Each ISO week the party gets three orders, picked from a fixed list by party
  and week: quests completed (5 per member), hard or epic quests (2 per member), quests with
  helpers (3), different rooms (3), or 3 quests of one category (kitchen, cleaning, laundry,
  garden). Progress is counted from the week's completions; a fulfilled order pays every member 60
  gold once.
- **Buildings.** Members donate gold to a building; once the funds reach 500 × the next level, it
  rises a level and the rest stays as funds.
- **Rare events.** For a party without an event the scheduler starts one at random, on average
  every two days; it appears in the feed (`event_started`) and as a `party` notification.

### Between members

- **Duels.** A member challenges another for 1 to 7 days with a stake of 0 to 500 gold each. On
  acceptance both stakes are taken; at the end whoever gained more XP from quests in that time
  gets both (a tie returns them). Open challenges can be declined or withdrawn. Start and result
  appear in the feed (`duel_started`, `duel_ended`).
- **Reactions.** Any member but the actor reacts to a feed entry with one emoji of a fixed set and
  may add a tip in gold (1 to 50 per tip, at most 100 per entry and member), which goes to the
  actor. A tip reaches the actor as a `party` notification.
- **Thank-you cards.** A member sends another member a card (an emoji and a message of at most
  200 characters, optionally about a quest), at most 10 a day; it appears in the feed (`thanks`)
  and reaches the recipient as a `party` notification.

## Consequences

- Migration `0010_adventure`: `talents`, `consumables`, `wheel_spins`, `season_tiers`,
  `campaign_chapters`, `guild_orders`, `buildings`, `events`, `duels`, `reactions`.
- `GET /party/adventure` gives the season, the campaign, this week's orders, the buildings, the
  current event and the duels in one answer for the app's adventure screen.
- Bonus sources are read in the completion transaction: a few more small queries per completion.
