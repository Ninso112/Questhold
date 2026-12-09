-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- The optional game systems a party turned off (ADR 0019). No row means on, so existing parties
-- keep everything.
CREATE TABLE party_features_off (
    party_id TEXT NOT NULL REFERENCES parties (id) ON DELETE CASCADE,
    feature TEXT NOT NULL,
    PRIMARY KEY (party_id, feature)
) WITHOUT ROWID;
