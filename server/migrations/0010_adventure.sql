-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Perks, party goals, duels and praise (ADR 0017).

CREATE TABLE talents (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key     TEXT NOT NULL,
    rank    INTEGER NOT NULL CHECK (rank > 0),
    PRIMARY KEY (user_id, key)
);

CREATE TABLE consumables (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    key     TEXT NOT NULL,
    count   INTEGER NOT NULL DEFAULT 0 CHECK (count >= 0),
    active  INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (user_id, key)
);

CREATE TABLE wheel_spins (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    prize   TEXT NOT NULL,
    PRIMARY KEY (user_id, day)
);

CREATE TABLE season_tiers (
    party_id   TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    season     TEXT NOT NULL,
    tier       TEXT NOT NULL,
    reached_at TEXT NOT NULL,
    PRIMARY KEY (party_id, season, tier)
);

CREATE TABLE campaign_chapters (
    party_id     TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    chapter      INTEGER NOT NULL,
    goal         INTEGER NOT NULL,
    progress     INTEGER NOT NULL DEFAULT 0,
    -- {locale: {title, text}}
    texts        TEXT NOT NULL,
    status       TEXT NOT NULL DEFAULT 'pending' CHECK (status IN ('pending', 'ready')),
    completed_at TEXT,
    PRIMARY KEY (party_id, chapter)
);

CREATE TABLE guild_orders (
    party_id TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    week     TEXT NOT NULL,
    key      TEXT NOT NULL,
    target   INTEGER NOT NULL,
    done_at  TEXT,
    PRIMARY KEY (party_id, week, key)
);

CREATE TABLE buildings (
    party_id TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    key      TEXT NOT NULL,
    level    INTEGER NOT NULL DEFAULT 0,
    funds    INTEGER NOT NULL DEFAULT 0,
    PRIMARY KEY (party_id, key)
);

CREATE TABLE events (
    id        TEXT PRIMARY KEY NOT NULL,
    party_id  TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    kind      TEXT NOT NULL,
    starts_at TEXT NOT NULL,
    ends_at   TEXT NOT NULL
);
CREATE INDEX events_party ON events (party_id, ends_at);

CREATE TABLE duels (
    id            TEXT PRIMARY KEY NOT NULL,
    party_id      TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    challenger_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    opponent_id   TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    stake         INTEGER NOT NULL,
    days          INTEGER NOT NULL,
    status        TEXT NOT NULL CHECK (status IN ('open', 'running', 'ended')),
    starts_at     TEXT,
    ends_at       TEXT,
    winner_id     TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at    TEXT NOT NULL
);
CREATE INDEX duels_party ON duels (party_id, status);

CREATE TABLE reactions (
    activity_id TEXT NOT NULL REFERENCES activities (id) ON DELETE CASCADE,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    emoji       TEXT NOT NULL,
    tip         INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (activity_id, user_id)
);
