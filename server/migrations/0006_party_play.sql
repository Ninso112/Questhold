-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Weekly bosses, streak shields, cursed quests, weekly reviews and quest swaps (ADR 0013).

ALTER TABLE users ADD COLUMN shields INTEGER NOT NULL DEFAULT 0 CHECK (shields BETWEEN 0 AND 3);
ALTER TABLE quests ADD COLUMN cursed_at TEXT;
ALTER TABLE parties ADD COLUMN streak_day TEXT;

CREATE TABLE bosses (
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    week        TEXT NOT NULL,
    hp          INTEGER NOT NULL,
    damage      INTEGER NOT NULL DEFAULT 0,
    -- {"<locale>": {"name", "description", "defeat"}}
    texts       TEXT NOT NULL,
    status      TEXT NOT NULL CHECK (status IN ('pending', 'ready')),
    reward      INTEGER,
    defeated_at TEXT,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (party_id, week)
);

CREATE TABLE shield_uses (
    user_id TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    day     TEXT NOT NULL,
    kind    TEXT NOT NULL CHECK (kind IN ('free', 'bought')),
    PRIMARY KEY (user_id, day)
);

CREATE TABLE weekly_reviews (
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    week        TEXT NOT NULL,
    locale      TEXT NOT NULL,
    day         TEXT NOT NULL,
    text        TEXT NOT NULL,
    source      TEXT NOT NULL CHECK (source IN ('ai', 'fallback')),
    data        TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    PRIMARY KEY (party_id, week, locale)
);

CREATE TABLE swaps (
    id              TEXT PRIMARY KEY NOT NULL,
    party_id        TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    from_user       TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    to_user         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    give_quest_id   TEXT NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    take_quest_id   TEXT NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    status          TEXT NOT NULL CHECK (status IN ('pending', 'accepted', 'declined', 'withdrawn')),
    created_at      TEXT NOT NULL,
    decided_at      TEXT
);
CREATE INDEX swaps_party ON swaps (party_id, status);
