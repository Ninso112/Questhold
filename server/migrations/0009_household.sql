-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Templates, rooms, steps, proof photos, rest days, shopping, dependencies and time windows
-- (ADR 0016).

CREATE TABLE rooms (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    emoji       TEXT NOT NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX rooms_party ON rooms (party_id);

CREATE TABLE quest_templates (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    title       TEXT NOT NULL,
    description TEXT,
    difficulty  TEXT NOT NULL CHECK (difficulty IN ('trivial', 'easy', 'medium', 'hard', 'epic')),
    room_id     TEXT REFERENCES rooms (id) ON DELETE SET NULL,
    steps       TEXT NOT NULL DEFAULT '[]', -- JSON array of step titles
    created_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at  TEXT NOT NULL
);
CREATE INDEX quest_templates_party ON quest_templates (party_id);

ALTER TABLE quests ADD COLUMN room_id TEXT REFERENCES rooms (id) ON DELETE SET NULL;
ALTER TABLE quests ADD COLUMN blocked_by TEXT REFERENCES quests (id) ON DELETE SET NULL;
ALTER TABLE quests ADD COLUMN window_start TEXT;
ALTER TABLE quests ADD COLUMN window_end TEXT;
-- ISO weekdays as bits: Monday = 1, Tuesday = 2, … Sunday = 64.
ALTER TABLE quests ADD COLUMN window_days INTEGER;

CREATE TABLE quest_steps (
    id          TEXT PRIMARY KEY NOT NULL,
    quest_id    TEXT NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    position    INTEGER NOT NULL,
    title       TEXT NOT NULL,
    done_by     TEXT REFERENCES users (id) ON DELETE SET NULL,
    done_at     TEXT
);
CREATE INDEX quest_steps_quest ON quest_steps (quest_id, position);

CREATE TABLE quest_photos (
    quest_id     TEXT PRIMARY KEY NOT NULL REFERENCES quests (id) ON DELETE CASCADE,
    user_id      TEXT REFERENCES users (id) ON DELETE SET NULL,
    image        BLOB NOT NULL,
    content_type TEXT NOT NULL,
    created_at   TEXT NOT NULL
);

CREATE TABLE rests (
    id          TEXT PRIMARY KEY NOT NULL,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    from_date   TEXT NOT NULL,
    until_date  TEXT NOT NULL,
    created_at  TEXT NOT NULL,
    CHECK (from_date <= until_date)
);
CREATE INDEX rests_user ON rests (user_id, until_date);

CREATE TABLE shopping_items (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    name        TEXT NOT NULL,
    added_by    TEXT REFERENCES users (id) ON DELETE SET NULL,
    checked_by  TEXT REFERENCES users (id) ON DELETE SET NULL,
    checked_at  TEXT,
    -- XP was given for this item once.
    rewarded    INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);
CREATE INDEX shopping_items_party ON shopping_items (party_id);

-- Errand awards (shopping) have no quest. Nothing references xp_awards, so it is rebuilt.
CREATE TABLE xp_awards_new (
    id              TEXT PRIMARY KEY NOT NULL,
    user_id         TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    quest_id        TEXT REFERENCES quests (id) ON DELETE CASCADE,
    reason          TEXT NOT NULL CHECK (reason IN ('completed', 'helped', 'errand')),
    amount          INTEGER NOT NULL,
    level_before    INTEGER NOT NULL,
    level_after     INTEGER NOT NULL,
    created_at      TEXT NOT NULL,
    UNIQUE (user_id, quest_id),
    CHECK ((quest_id IS NULL) = (reason = 'errand'))
);
INSERT INTO xp_awards_new SELECT id, user_id, quest_id, reason, amount, level_before, level_after, created_at
FROM xp_awards;
DROP TABLE xp_awards;
ALTER TABLE xp_awards_new RENAME TO xp_awards;
CREATE INDEX xp_awards_quest ON xp_awards (quest_id);
CREATE INDEX xp_awards_user ON xp_awards (user_id, created_at);
