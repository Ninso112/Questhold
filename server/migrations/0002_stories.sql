-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- AI stories (phase 4).

-- Bumped whenever a new story is requested; a generator only stores its result if the revision
-- is unchanged, so an outdated answer never overwrites a newer request.
ALTER TABLE quests ADD COLUMN story_rev INTEGER NOT NULL DEFAULT 0;

-- Narrative style per party, append-only: the newest row is the current style.
-- A row with preset_id NULL means "use the server default".
CREATE TABLE party_style_versions (
    id                  TEXT PRIMARY KEY,
    party_id            TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    preset_id           TEXT,
    custom_instructions TEXT,
    custom_mode         TEXT CHECK (custom_mode IN ('append', 'replace')),
    created_by          TEXT REFERENCES users (id) ON DELETE SET NULL,
    created_at          TEXT NOT NULL,
    CHECK (preset_id IS NOT NULL OR custom_instructions IS NULL),
    CHECK ((custom_instructions IS NULL) = (custom_mode IS NULL))
);
CREATE INDEX party_style_versions_party ON party_style_versions (party_id, created_at);

-- AI requests per party and UTC day, for the daily limits.
CREATE TABLE ai_usage (
    day      TEXT NOT NULL,
    party_id TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    calls    INTEGER NOT NULL,
    PRIMARY KEY (day, party_id)
);
