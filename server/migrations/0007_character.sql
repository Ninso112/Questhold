-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Quest categories, items and pets (ADR 0014).

ALTER TABLE quests ADD COLUMN category TEXT NOT NULL DEFAULT 'other';

CREATE TABLE inventory (
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    item_key    TEXT NOT NULL,
    displayed   INTEGER NOT NULL DEFAULT 0,
    obtained_at TEXT NOT NULL,
    PRIMARY KEY (user_id, item_key)
);

CREATE TABLE pets (
    user_id     TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    species     TEXT NOT NULL,
    name        TEXT NOT NULL,
    fed_until   TEXT,
    adopted_at  TEXT NOT NULL
);
