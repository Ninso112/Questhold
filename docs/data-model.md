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

    party {
        text id PK
        text name
        text time_zone "IANA, e.g. Europe/Berlin"
        text chronicle_time "local HH:MM, default 20:00"
        text chronicle_when_empty "encourage | skip"
        text created_at
    }
    user {
        text id PK
        text username UK "case-insensitive"
        text email UK "optional"
        text display_name
        text password_hash "Argon2id"
        text locale "BCP 47, e.g. de"
        text avatar_icon "null = initials"
        text party_id FK "null until joined"
        text party_role "admin | member"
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
```

## Rules

### Users and parties

- A user belongs to at most one party (`party_id`), see [ADR 0002](decisions/0002-one-party-per-user.md).
  A freshly registered user without invite has no party until they create or join one.
- `username` is required and unique (compared case-insensitively). `email` is optional; if set, it is
  unique too and can be used to sign in. The server sends no email.
- The creator of a party is its first `admin`. Admins invite, remove members, change roles and issue
  password-reset codes. A party always keeps at least one admin; the last member leaving deletes it.
- Level and title are not stored: they are derived from `xp` through the XP curve, so a curve change
  needs no migration.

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
- Types in v0.1: `member_joined`, `member_left`, `quest_created`, `quest_completed`, `level_up`.

### Notifications

- Each user switches every notification type on or off (`notify_*`, all on by default); pushes and
  the app's own notifications both follow these settings. See [notifications](notifications.md).
- A push token belongs to one device and one user: registering it again moves it to the current
  user. Tokens the push service reports as invalid are deleted.

### Difficulty and XP ranges

| Difficulty | XP range | Default |
|------------|----------|---------|
| `trivial`  | 5–15     | 10      |
| `easy`     | 10–30    | 20      |
| `medium`   | 25–60    | 40      |
| `hard`     | 50–120   | 80      |
| `epic`     | 100–250  | 175     |

The ranges are defined in one place in the server and published through `GET /api/v1/meta`.
