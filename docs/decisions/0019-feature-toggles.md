# 0019: Feature toggles per party

Status: Accepted

## Context

Questhold grew many optional game systems (ADR 0012–0017). Some households want all of them; others
want a plain shared to-do list with stories and levels. The party admins should decide, per party,
which systems exist, without losing anything when they change their mind.

## Decision

- **Core, always on:** quests, stories, XP, levels, titles, day streaks (and their shields), the
  feed with reactions and thank-you cards, recurring quests, household helpers (steps, photos,
  templates, rest days, maintenance), the calendar and board links.
- **Toggles** (`features` keys), each on or off for the whole party:

  | Key            | System                                              | Needs  |
  |----------------|-----------------------------------------------------|--------|
  | `gold`         | gold, the shop, party rewards, bounties, tips       |        |
  | `boss`         | the weekly boss                                     |        |
  | `curses`       | cursed quests                                       |        |
  | `swaps`        | quest swaps                                         |        |
  | `drops`        | item drops on completion                            | `gold` |
  | `pets`         | pets                                                | `gold` |
  | `perks`        | talents, consumables and the wheel                  | `gold` |
  | `duels`        | duels                                               | `gold` |
  | `adventure`    | seasons, the campaign, guild orders, buildings, rare events | `gold` |
  | `rooms`        | rooms                                               |        |
  | `shopping`     | the shopping list                                   |        |
  | `achievements` | badges                                              |        |
  | `portraits`    | AI portraits of profile pictures                    |        |
  | `chronicle`    | the nightly chronicle and the weekly review         |        |

- **Dependencies are kept on write:** turning a system on turns on what it needs, turning one off
  turns off what needs it. The stored set is therefore always consistent; nothing is computed on
  read. Turning `gold` back on does not turn its dependants back on: the admins choose again.
- **Storage:** `party_features_off (party_id, feature)`, one row per system that is off. Existing
  parties have no rows and keep everything on; a system added later starts on everywhere, so a new
  profile must list it to keep it off.
- **Profiles** when founding a party (`POST /party` with `profile`): `simple` (core only),
  `standard` (core with `gold`, `boss`, `achievements`, `chronicle`) and `all`, the default, so
  older apps found parties as before. Afterwards the admins change single systems with
  `PATCH /party` (`features`, only the keys to change); every member reads them in
  `GET /party` (`features`, every key).
- **Enforced by the server:**
  - A system that is off hands out nothing: no gold anywhere (awards, boss, errands, bounties are
    given back to their stakers), no drops, no curse bonus, no pet, talent, consumable, building or
    event bonus (consumables stay active until the system is back), no season, campaign or order
    progress, no badges in profiles.
  - Its endpoints answer `403 feature_disabled` with `details.feature`, in the request's language.
    `GET /party/adventure` keeps its shape for older apps and belongs to `adventure`; the duels
    have their own list, `GET /party/duels`.
  - The scheduler skips the party for the system (curses, events, duels, chronicle and weekly
    review) and makes no AI call for it (boss texts, chapters, curse retellings, chronicles,
    portraits).
  - Turning a system off deletes nothing. Gold balances, items, pets, talents, running duels, the
    season and campaign, buildings, rooms and the shopping list wait; after turning it on again
    the party carries on where it stopped. A duel whose end passed while duels were off is settled
    once they are back, over its original window.
- **The app** hides what is off completely: tabs, cards, fields, actions and notification
  channels. The settings screen lists every system with a short description, names its
  dependencies and is editable by admins only.

## Consequences

- Every handler of an optional system checks its toggle through `AuthUser::party_with`; the
  completion and the scheduler jobs load the party's toggles once.
- Older apps keep working: they get `feature_disabled` with a translated message for what is off
  and ignore the new fields.
- A new optional system needs a key here, in the OpenAPI enum, in the app's settings screen and in
  the profiles.
