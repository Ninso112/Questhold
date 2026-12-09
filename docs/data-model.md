# Data model

The server stores everything in SQLite (see [ADR 0001](decisions/0001-monorepo-and-tech-stack.md)).
SQL stays portable so PostgreSQL can be added later.

Conventions:

- Primary keys are UUIDv7 (`TEXT`), sortable by creation time.
- Timestamps are UTC instants (`TEXT`, RFC 3339). Calendar dates without time (`due_date`) are
  local dates in the party's time zone.
- Enums are stored as `TEXT` with a `CHECK` constraint.
- Secrets (passwords, refresh tokens, reset codes) are stored only as hashes.

## Overview

Tables marked _(phase N)_ are planned for later phases and listed here so the core tables
already fit them.

```mermaid
erDiagram
    party ||--o{ user : "has members"
    party ||--o{ invite : issues
    party ||--o{ quest : owns
    party ||--o{ quest_series : owns
    party ||--o{ activity : "feed of"
    user ||--o{ refresh_token : "signs in with"
    user ||--o{ password_reset : "may reset with"
    user ||--o{ quest : creates
    user |o--o{ quest : "is assigned / accepts"
    quest ||--o| quest_completion : "completed once"
    quest_completion ||--|{ xp_award : grants
    user ||--o{ xp_award : earns
    quest_series |o--o{ quest : "generates occurrences"
    party ||--o{ chronicle : "nightly"
    user ||--o{ device : "receives pushes on"
    party ||--o{ party_style_version : "narrated in"
    party ||--o{ ai_usage : "counts AI requests"
    user ||--o| avatar : "pictured by"
    user ||--o{ hero_description : "described in"
    party ||--o{ reward : offers
    reward ||--o{ redemption : "redeemed as"
    user ||--o{ redemption : redeems
    quest ||--o{ bounty : "carries"
    party ||--o{ boss : "fights weekly"
    user ||--o{ shield_use : "covered by"
    party ||--o{ weekly_review : "reviewed in"
    party ||--o{ swap : "trades in"
    user ||--o{ inventory_item : owns
    user ||--o| pet : keeps
    party ||--o{ party_feature_off : "turned off"

    party {
        text id PK
        text name
        text time_zone "IANA, e.g. Europe/Berlin"
        int xp "every XP its quests awarded"
        text chronicle_time "local HH:MM, default 20:00"
        text chronicle_when_empty "encourage | skip"
        text created_at
        text streak_day "last local day shields were checked"
    }
    party_feature_off {
        text party_id PK,FK
        text feature PK "gold | boss | curses | swaps | drops | pets | perks | duels | adventure | rooms | shopping | achievements | portraits | chronicle"
    }
    user {
        text id PK
        text username UK "case-insensitive"
        text email UK "optional"
        text display_name
        text password_hash "Argon2id"
        text locale "BCP 47, e.g. de"
        text avatar_icon "emoji or legacy key; null = initials"
        text avatar_frame "unlocked frame key, null = none"
        text epithet "from level 5, max 40 chars"
        int gold "spendable balance"
        int shields "bought streak shields, max 3"
        int notify_party "0/1"
        text party_id FK "null until joined"
        text party_role "admin | member"
        int server_admin "ADR 0015"
        int xp "cached sum of xp_award"
        int notify_quest_assigned "and quest_completed, level_up, chronicle, reminders: 0/1"
        text created_at
    }
    device {
        text id PK
        text user_id FK
        text platform "fcm"
        text token UK
        text created_at
    }
    invite {
        text id PK
        text party_id FK
        text code UK "short, random"
        text created_by FK
        text expires_at
        int max_uses
        int uses
        text revoked_at
    }
    refresh_token {
        text id PK
        text user_id FK
        text family_id "rotation chain"
        text token_hash UK
        text expires_at
        text revoked_at
        text replaced_by
    }
    password_reset {
        text id PK
        text user_id FK
        text code_hash
        text created_by FK "party admin"
        text expires_at
        text used_at
    }
    quest {
        text id PK
        text party_id FK
        text series_id FK "null = one-off"
        text created_by FK
        text title "user input"
        text description "user input"
        text difficulty "trivial..epic"
        text assignee_id FK "null = everyone"
        text accepted_by FK "optional claim"
        text due_date "local date"
        text due_time "local HH:MM, optional"
        text status "open | completed"
        int xp_reward "clamped to difficulty range"
        text story_status "pending | ready | fallback"
        text story_title
        text story_text
        text completion_story
        text story_locale
        int story_rev "bumped per story request"
        text style_preset "creator level 12+, null = party style"
        text cursed_at "set after 3 days unclaimed"
        text category "kitchen..other, from the AI"
        text created_at
        text updated_at
    }
    quest_completion {
        text quest_id PK
        text completed_by FK
        text completed_at
    }
    xp_award {
        text id PK
        text user_id FK
        text quest_id FK
        text reason "completed | helped"
        int amount
        text created_at
    }
    quest_series {
        text id PK
        text party_id FK
        text rrule "RFC 5545 subset, canonical"
        text dtstart "local date, anchor"
        int active
        int streak
        int best_streak
    }
    chronicle {
        text party_id PK
        text day PK "party-local date"
        text locale PK
        text text "null if skipped"
        text source "ai | fallback | skipped"
        text created_at
    }
    activity {
        text id PK
        text party_id FK
        text actor_id FK
        text type
        text quest_id FK
        text data "JSON"
        text created_at
    }
    party_style_version {
        text id PK
        text party_id FK
        text preset_id "null = server default"
        text custom_instructions "max 2000 chars"
        text custom_mode "append | replace"
        text created_by FK
        text created_at
    }
    ai_usage {
        text day PK "UTC date"
        text party_id PK
        int calls
    }
    avatar {
        text user_id PK
        blob image "JPEG/PNG, max 1 MB"
        text content_type
        int rev "for caching"
        text status "photo | painting | ready"
        int portraits_today "and portraits_day: daily limit"
        text updated_at
    }
    hero_description {
        text user_id PK
        text locale PK
        text day "party-local date it was written"
        text text
    }
    reward {
        text id PK
        text party_id FK
        text title
        text description
        int cost "gold"
        int min_level "null = any"
        text created_by FK
        text created_at
        text archived_at "null = offered"
    }
    redemption {
        text id PK
        text reward_id FK
        text user_id FK
        int cost "price at redemption"
        text created_at
    }
    bounty {
        text quest_id PK
        text user_id PK
        int amount
    }
    boss {
        text party_id PK
        text week PK "ISO week, e.g. 2026-W50"
        int hp
        int damage
        text texts "JSON: locale -> name, description, defeat"
        text status "pending | ready (texts)"
        text defeated_at
        int reward "gold per member"
    }
    shield_use {
        text user_id PK
        text day PK "party-local date covered"
        text kind "free | bought"
    }
    weekly_review {
        text party_id PK
        text week PK
        text locale PK
        text day "the Sunday"
        text text
        text source "ai | fallback"
        text created_at
    }
    swap {
        text id PK
        text party_id FK
        text from_user FK
        text to_user FK
        text give_quest_id FK "the offerer's quest"
        text take_quest_id FK "the other's quest"
        text status "pending | accepted | declined | withdrawn"
        text created_at
    }
    inventory_item {
        text user_id PK
        text item_key PK "from the server's catalogue"
        int displayed "0/1, max 3 per user"
        text obtained_at
    }
    pet {
        text user_id PK
        text species
        text name
        text fed_until
        text adopted_at
    }
    backup_settings {
        int id PK "always 1"
        int webdav_enabled
        text webdav_url
        text webdav_username
        text webdav_password "never returned"
        int keep "1-90"
        text last_run_at
        int last_ok
        int last_uploaded
        text last_error
        int last_size
    }
```

## Rules

### Users and parties

- A user belongs to at most one party (`party_id`), see [ADR 0002](decisions/0002-one-party-per-user.md).
  A freshly registered user without invite has no party until they create or join one.
- `username` is required and unique (compared case-insensitively). `email` is optional; if set, it is
  unique too and can be used to sign in. The server sends no email.
- The creator of a party is its first `admin`. Admins invite, remove members, change roles and issue
  password-reset codes (not for the server admin, whose code comes from `questhold-server reset-code`).
  A party always keeps at least one admin; the last member leaving deletes it.
- Level and title are not stored: they are derived from `xp` through the XP curve, so a curve change
  needs no migration.
- Optional game systems are on unless the party has a row in `party_features_off` for them
  ([ADR 0019](decisions/0019-feature-toggles.md)). Founding picks a profile (`simple`, `standard`,
  `all`); admins change single systems later, and dependencies follow on write (turning `gold` off
  also turns off `drops`, `pets`, `perks`, `duels` and `adventure`). Turning a system off deletes
  nothing; its endpoints answer `feature_disabled` until it is back.
- `server_admin` marks who may change server-wide settings (backups): whoever registered with the
  setup code, on older servers the oldest account ([ADR 0015](decisions/0015-self-updates-and-backups.md)).

### Permissions

Households trust each other: members can do most things, admins manage the party, the server admin
manages the server. Everything is scoped to the caller's own party; another party's data answers 404.

| Who | May |
|-----|-----|
| member | create, edit and delete any open quest (also one assigned to someone else, including its difficulty), check steps (uncheck only their own), add and remove proof photos, claim, complete (an assigned quest only as its assignee), add and withdraw their own bounty, manage rooms, templates and the shopping list, redeem rewards, offer and answer swaps and duels, donate to buildings, react, tip and send thanks, manage their own profile, pet, talents, consumables, rest days and private link |
| admin | everything a member may, plus: change the party's settings (including which game systems are on) and narrative style, invite, change roles, remove members, issue reset codes (not for the server admin), create, edit and archive rewards, undo redemptions |
| server admin | the backup settings (`/admin/backup`); a reset code for them comes from `questhold-server reset-code` |

### Heroes

- A picture (`avatar`) takes precedence over `avatar_icon`. It is served only to the own party.
  With an image model the server paints a portrait from the uploaded photo in the background and
  replaces the photo with it; see [ADR 0012](decisions/0012-heroes.md).
- Frames, app themes, badges, the epithet (level 5) and quest styles (level 12) are unlocked by
  level or milestones; unlocks and badges are derived from `xp_award`, never stored. The server
  rejects a frame, epithet or quest style above the member's level.
- `hero_description`: at most one AI text per member, language and party-local day.
- `gold` changes only in the transaction that earns or spends it (awards, bounties, redemptions,
  boss rewards, shop, shields, pet food) and never goes below zero. A redemption needs enough gold
  and the reward's `min_level`; an admin undoing it deletes the row and refunds `cost`. Rewards
  are archived, not deleted. Deleting an open quest refunds its bounties.
- See [ADR 0012](decisions/0012-heroes.md), [ADR 0013](decisions/0013-party-play.md) and
  [ADR 0014](decisions/0014-character.md); numbers in [game mechanics](game-mechanics.md).

### Party play

- One `boss` per party and ISO week (party time zone), created on first use; `damage` grows in the
  completion transaction, `defeated_at` is set once when it reaches `hp`.
- `shield_use` marks a day covered for a member's day streak; the scheduler writes at most one per
  member and day and records the checked day in `parties.streak_day`.
- `cursed_at` is set once by the scheduler; completion pays 1.5 × `xp_reward`.
- `swap`: both quests must still belong to their side when the offer is accepted (assigned to, or
  claimed by, that member).

### Quests

- A quest is `open` or `completed`. Open quests can be edited and deleted; completed ones are history.
- `assignee_id = null` means everyone in the party. If set, only the assignee may complete it.
- `accepted_by` is an optional claim ("I'm on it") and does not restrict who may complete the quest.
- A quest is completed exactly once (`quest_completion.quest_id` is the primary key). On completion the
  completer may name helpers; the completer and every helper each get one `xp_award` of the full
  `xp_reward`. `UNIQUE (user_id, quest_id)` on `xp_award` guarantees no double XP.
  See [ADR 0005](decisions/0005-quest-completion-and-helpers.md).
- `xp_reward` is set to the default of its difficulty on creation, so a quest is usable at once;
  the AI story may later adjust it within the range (server-side clamping).
- Recurring tasks: a `quest_series` holds the RRULE (anchored at `dtstart`, the current due date).
  An active series has exactly one open quest, its current occurrence. Completing it creates the next
  occurrence as a copy (story included) and grows `streak`; if it is still open when a later
  occurrence is due, the scheduler moves it there and resets `streak`. Ending the series or deleting
  the current occurrence sets `active = 0`; completed occurrences keep their `series_id`.
  See [ADR 0008](decisions/0008-recurring-quests-and-chronicle.md).

### Stories and styles

- A quest's story is written in the background (`story_status`: `pending` → `ready`, or
  `fallback` for template text). A new title or description bumps `story_rev` and starts over; a
  result is only stored if `story_rev` is unchanged. Only open quests take the story's suggested
  XP (clamped to the difficulty's range).
- `party_style_version` is append-only: the newest row is the party's style; a row without preset
  means "server default". See [AI stories](ai-stories.md) and
  [ADR 0007](decisions/0007-ai-stories.md).

### Nightly chronicle

- One `chronicle` row per party, party-local day and language spoken in the party; the primary key
  makes the scheduler job idempotent across restarts. It summarises the day's `xp_award`s per
  hero (quest titles, XP, helping, streaks, level-ups), never whole stories.
- `skipped` rows (empty day with `chronicle_when_empty = skip`) only mark the day as done.

### Feed

- `activity` stores structured events (`type` + JSON `data`), never rendered text. Clients and push
  notifications render them in the reader's language.
- Types in v0.1: `member_joined`, `member_left`, `quest_created`, `quest_completed`, `level_up`,
  `reward_redeemed`, `boss_defeated`, `party_level_up`, `quest_cursed`, `quest_swapped`,
  `item_found`.

### Notifications

- Each user switches every notification type on or off (`notify_*`, all on by default); pushes and
  the app's own notifications both follow these settings. See [notifications](notifications.md).
- A push token belongs to one device and one user: registering it again moves it to the current
  user. Tokens the push service reports as invalid are deleted.

### Household

- Rooms, templates, steps, proof photos, rests, the shopping list, dependencies (`quests.blocked_by`)
  and time windows (`window_start`, `window_end`, `window_days` as weekday bits, Monday = 1) follow
  [ADR 0016](decisions/0016-household.md). The next occurrence of a series copies room, window and
  steps (unchecked), not the dependency.
- `xp_awards.quest_id` is `null` only for `errand` awards (the shopping list). `users.xp` sums all
  of a user's awards; party XP, the boss, deeds and the chronicle join quests and so leave errands out.

### Adventure

- Talents, consumables, wheel spins, season tiers, campaign chapters, guild orders, buildings,
  events, duels and reactions follow [ADR 0017](decisions/0017-adventure.md).
- `season_tiers`, `guild_orders.done_at` and `campaign_chapters.completed_at` make sure each reward
  is paid once; they are written in the completion transaction.
- A running duel holds both stakes; the scheduler settles it once (`status = 'ended'`).
- `reactions.tip` is the total a member gave the actor of that entry (at most 100).

### Private links

- A member has at most one link (`links`, keyed by the member); only the SHA-256 of its token is
  stored, so the link is shown once, at creation ([ADR 0018](decisions/0018-clients.md)).
- A link opens the iCalendar subscription and the kitchen board of the party it was made in, and
  only while its member still belongs to that party.

### Backups

- One `backup_settings` row. A daily copy (`VACUUM INTO`) goes to `auto-backups/` next to the
  database, the newest `keep` stay; with WebDAV enabled each copy is uploaded and older Questhold
  copies there beyond `keep` are deleted. The last run's result is stored for the app.

### Difficulty and XP ranges

| Difficulty | XP range | Default |
|------------|----------|---------|
| `trivial`  | 5–15     | 10      |
| `easy`     | 10–30    | 20      |
| `medium`   | 25–60    | 40      |
| `hard`     | 50–120   | 80      |
| `epic`     | 100–250  | 175     |

The ranges are defined in one place in the server and published through `GET /api/v1/meta`.
