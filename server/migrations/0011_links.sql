-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- A member's private calendar and board link (ADR 0018); only its SHA-256 is kept.
CREATE TABLE links (
    user_id     TEXT PRIMARY KEY NOT NULL REFERENCES users (id) ON DELETE CASCADE,
    party_id    TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    token_hash  TEXT NOT NULL UNIQUE,
    created_at  TEXT NOT NULL
);
