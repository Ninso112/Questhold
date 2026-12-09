-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Every XP the party's quests awarded, kept as a running total instead of summed on each
-- completion (audit P2). Errands do not count, as before.
ALTER TABLE parties ADD COLUMN xp INTEGER NOT NULL DEFAULT 0;
UPDATE parties SET xp = (
    SELECT COALESCE(SUM(a.amount), 0) FROM xp_awards a JOIN quests q ON q.id = a.quest_id
    WHERE q.party_id = parties.id
);
