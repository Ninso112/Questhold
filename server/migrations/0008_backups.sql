-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Server admins and backups (ADR 0015).

ALTER TABLE users ADD COLUMN server_admin INTEGER NOT NULL DEFAULT 0;
-- On existing servers the oldest account registered with the setup code.
UPDATE users SET server_admin = 1 WHERE id = (SELECT id FROM users ORDER BY created_at, id LIMIT 1);

CREATE TABLE backup_settings (
    id              INTEGER PRIMARY KEY CHECK (id = 1),
    webdav_enabled  INTEGER NOT NULL DEFAULT 0,
    webdav_url      TEXT,
    webdav_username TEXT,
    webdav_password TEXT,
    keep            INTEGER NOT NULL DEFAULT 7 CHECK (keep BETWEEN 1 AND 90),
    last_run_at     TEXT,
    last_ok         INTEGER,
    last_uploaded   INTEGER,
    last_error      TEXT,
    last_size       INTEGER
);
INSERT INTO backup_settings (id) VALUES (1);
