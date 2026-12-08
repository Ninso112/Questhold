-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Push devices and per-user notification settings (phase 8).

-- A push token belongs to one user at a time; registering it again moves it.
CREATE TABLE devices (
    id          TEXT PRIMARY KEY NOT NULL,
    user_id     TEXT NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    platform    TEXT NOT NULL CHECK (platform IN ('fcm')),
    token       TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL
);
CREATE INDEX devices_user ON devices (user_id);

ALTER TABLE users ADD COLUMN notify_quest_assigned INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users ADD COLUMN notify_quest_completed INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users ADD COLUMN notify_level_up INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users ADD COLUMN notify_chronicle INTEGER NOT NULL DEFAULT 1;
ALTER TABLE users ADD COLUMN notify_reminders INTEGER NOT NULL DEFAULT 1;
