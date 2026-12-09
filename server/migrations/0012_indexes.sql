-- SPDX-FileCopyrightText: 2026 Questhold contributors
-- SPDX-License-Identifier: GPL-3.0-or-later

-- Indexes for the scheduler's queries across all parties and for per-member caps (audit P3).

-- roll_forward: open occurrences of every series, across parties.
CREATE INDEX quests_open_series ON quests (series_id) WHERE status = 'open';
-- settle_duels: running duels that have ended.
CREATE INDEX duels_due ON duels (status, ends_at);
-- Combo window and the errand cap: one member's awards of one kind since a moment.
CREATE INDEX xp_awards_user_reason ON xp_awards (user_id, reason, created_at);
-- Deleting a quest cascades to its feed entries.
CREATE INDEX activities_quest ON activities (quest_id);
