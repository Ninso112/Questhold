-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Avatars, hero profiles, gold, rewards and bounties (ADR 0012).

ALTER TABLE users ADD COLUMN avatar_frame TEXT;
ALTER TABLE users ADD COLUMN epithet TEXT;
-- Spendable gold; everyone starts with the XP earned so far.
ALTER TABLE users ADD COLUMN gold INTEGER NOT NULL DEFAULT 0 CHECK (gold >= 0);
UPDATE users SET gold = xp;
ALTER TABLE users ADD COLUMN notify_party INTEGER NOT NULL DEFAULT 1;
ALTER TABLE quests ADD COLUMN style_preset TEXT;

-- The profile picture: an uploaded photo, or the portrait painted from it.
CREATE TABLE avatars (
    user_id         TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    image           BLOB NOT NULL,
    content_type    TEXT NOT NULL,
    rev             INTEGER NOT NULL,
    status          TEXT NOT NULL CHECK (status IN ('photo', 'painting', 'ready')),
    -- Portraits painted on `portrait_day` (UTC date), for the daily limit.
    portrait_day    TEXT,
    portraits       INTEGER NOT NULL DEFAULT 0,
    updated_at      TEXT NOT NULL
);

-- AI description of a hero, one per language; rewritten at most once per party-local day.
CREATE TABLE hero_descriptions (
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    locale      TEXT NOT NULL,
    day         TEXT NOT NULL,
    text        TEXT NOT NULL,
    PRIMARY KEY (user_id, locale)
);

CREATE TABLE rewards (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT,
    cost        INTEGER NOT NULL CHECK (cost > 0),
    min_level   INTEGER,
    created_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at  TEXT NOT NULL,
    archived_at TEXT
);
CREATE INDEX rewards_party ON rewards (party_id);

CREATE TABLE redemptions (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    reward_id   TEXT NOT NULL REFERENCES rewards (id) ON DELETE CASCADE,
    user_id     TEXT REFERENCES users (id) ON DELETE SET NULL,
    title       TEXT NOT NULL,
    cost        INTEGER NOT NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX redemptions_party ON redemptions (party_id, id);

-- Gold put on an open quest; paid to whoever completes it.
CREATE TABLE bounties (
    quest_id    TEXT NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    amount      INTEGER NOT NULL CHECK (amount > 0),
    PRIMARY KEY (quest_id, user_id)
);
