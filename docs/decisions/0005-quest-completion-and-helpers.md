# 0005: Quest completion, helpers and accepting

Status: Accepted

## Context

Household chores are often done together, but each quest exists once. Offline clients retry
requests, so completing must never award XP twice.

## Decision

- A quest is completed **exactly once**. The completer may list **helpers** (other party members);
  the completer and each helper receive the **full** `xp_reward`. *Amended in v0.2.0 (audit B2):
  naming every member as helper multiplied the rewards, so a helper now gets half the base XP
  (at least 1, or their share of the steps if more) and the same amount in gold.*
- Completing is idempotent: repeating the same request from the same user returns the existing
  completion with HTTP 200. A completion by someone else after the quest is done returns 409.
- If the quest is assigned to a person, only that person may complete it (they may still name
  helpers). Quests for everyone can be completed by any member.
- **Accepting** is optional: it marks a quest as "I'm on it" and can be withdrawn. It does not
  restrict who may complete the quest.
- Helpers are fixed at completion; they cannot be added afterwards in v0.1.

## Consequences

- Each XP grant is a row in `xp_award` with `UNIQUE (user_id, quest_id)`.
- The feed shows one `quest_completed` event that lists the helpers.
