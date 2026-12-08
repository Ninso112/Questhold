-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Recurring quests, streaks and the nightly chronicle (phase 5).

-- An active series always has exactly one open quest (its current occurrence).
CREATE TABLE quest_series (
    id          TEXT PRIMARY KEY NOT NULL,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    rrule       TEXT NOT NULL,
    dtstart     TEXT NOT NULL,
    active      INTEGER NOT NULL DEFAULT 1,
    streak      INTEGER NOT NULL DEFAULT 0,
    best_streak INTEGER NOT NULL DEFAULT 0,
    created_at  TEXT NOT NULL
);
CREATE INDEX quest_series_party ON quest_series (party_id);

ALTER TABLE quests ADD COLUMN series_id TEXT REFERENCES quest_series (id) ON DELETE SET NULL;
CREATE INDEX quests_series ON quests (series_id);

-- Local time (party time zone) of the nightly chronicle, and what to do on days without quests.
ALTER TABLE parties ADD COLUMN chronicle_time TEXT NOT NULL DEFAULT '20:00';
ALTER TABLE parties ADD COLUMN chronicle_when_empty TEXT NOT NULL DEFAULT 'encourage'
    CHECK (chronicle_when_empty IN ('encourage', 'skip'));

-- One chronicle per party, local day and language; the key makes the job idempotent.
CREATE TABLE chronicles (
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    day         TEXT NOT NULL,
    locale      TEXT NOT NULL,
    text        TEXT,
    source      TEXT NOT NULL CHECK (source IN ('ai', 'fallback', 'skipped')),
    created_at  TEXT NOT NULL,
    PRIMARY KEY (party_id, day, locale),
    CHECK ((text IS NULL) = (source = 'skipped'))
);
