-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Core schema, see docs/data-model.md. Portable SQL (SQLite now, PostgreSQL later).
-- IDs are UUIDv7 text, timestamps are UTC "YYYY-MM-DDTHH:MM:SSZ" text (sortable).

CREATE TABLE parties (
    id          TEXT PRIMARY KEY NOT NULL,
    name        TEXT NOT NULL,
    time_zone   TEXT NOT NULL,
    created_at  TEXT NOT NULL
);

CREATE TABLE users (
    id              TEXT PRIMARY KEY NOT NULL,
    username        TEXT NOT NULL,
    email           TEXT,
    display_name    TEXT NOT NULL,
    password_hash   TEXT NOT NULL,
    locale          TEXT NOT NULL,
    avatar_icon     TEXT,
    party_id        TEXT REFERENCES parties (id) ON DELETE SET NULL,
    party_role      TEXT CHECK (party_role IN ('admin', 'member')),
    joined_at       TEXT,
    xp              INTEGER NOT NULL DEFAULT 0,
    created_at      TEXT NOT NULL,
    CHECK ((party_id IS NULL) = (party_role IS NULL))
);
CREATE UNIQUE INDEX users_username_unique ON users (lower(username));
CREATE UNIQUE INDEX users_email_unique ON users (lower(email));
CREATE INDEX users_party ON users (party_id);

CREATE TABLE invites (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    code        TEXT NOT NULL UNIQUE,
    created_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    expires_at  TEXT NOT NULL,
    max_uses    INTEGER NOT NULL,
    uses        INTEGER NOT NULL DEFAULT 0,
    revoked_at  TEXT,
    created_at  TEXT NOT NULL
);
CREATE INDEX invites_party ON invites (party_id);

CREATE TABLE refresh_tokens (
    id          TEXT PRIMARY KEY NOT NULL,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    family_id   TEXT NOT NULL,
    token_hash  TEXT NOT NULL UNIQUE,
    expires_at  TEXT NOT NULL,
    revoked_at  TEXT,
    replaced_by TEXT,
    created_at  TEXT NOT NULL
);
CREATE INDEX refresh_tokens_family ON refresh_tokens (family_id);
CREATE INDEX refresh_tokens_user ON refresh_tokens (user_id);

CREATE TABLE password_resets (
    id          TEXT PRIMARY KEY NOT NULL,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    code_hash   TEXT NOT NULL,
    created_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    expires_at  TEXT NOT NULL,
    used_at     TEXT,
    created_at  TEXT NOT NULL
);
CREATE INDEX password_resets_user ON password_resets (user_id);

CREATE TABLE quests (
    id                  TEXT PRIMARY KEY NOT NULL,
    party_id            TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    created_by          TEXT REFERENCES users (id) ON DELETE SET NULL,
    title               TEXT NOT NULL,
    description         TEXT,
    difficulty          TEXT NOT NULL CHECK (difficulty IN ('trivial', 'easy', 'medium', 'hard', 'epic')),
    xp_reward           INTEGER NOT NULL,
    assignee_id         TEXT REFERENCES users (id) ON DELETE SET NULL,
    accepted_by         TEXT REFERENCES users (id) ON DELETE SET NULL,
    due_date            TEXT,
    due_time            TEXT,
    due_at              TEXT,
    status              TEXT NOT NULL CHECK (status IN ('open', 'completed')),
    story_status        TEXT NOT NULL CHECK (story_status IN ('pending', 'ready', 'fallback')),
    story_title         TEXT,
    story_text          TEXT,
    completion_story    TEXT,
    story_locale        TEXT,
    created_at          TEXT NOT NULL,
    updated_at          TEXT NOT NULL
);
CREATE INDEX quests_party_status ON quests (party_id, status);

CREATE TABLE quest_completions (
    quest_id        TEXT PRIMARY KEY NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    completed_by    TEXT REFERENCES users (id) ON DELETE SET NULL,
    completed_at    TEXT NOT NULL
);
CREATE INDEX quest_completions_completed_at ON quest_completions (completed_at);

CREATE TABLE xp_awards (
    id              TEXT PRIMARY KEY NOT NULL,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    quest_id        TEXT NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    reason          TEXT NOT NULL CHECK (reason IN ('completed', 'helped')),
    amount          INTEGER NOT NULL,
    level_before    INTEGER NOT NULL,
    level_after     INTEGER NOT NULL,
    created_at      TEXT NOT NULL,
    UNIQUE (user_id, quest_id)
);
CREATE INDEX xp_awards_quest ON xp_awards (quest_id);

CREATE TABLE activities (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    actor_id    TEXT REFERENCES users (id) ON DELETE SET NULL,
    type        TEXT NOT NULL,
    quest_id    TEXT REFERENCES quests (id) ON DELETE SET NULL,
    data        TEXT NOT NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX activities_party ON activities (party_id, id);
