# 0012: Heroes: pictures, profiles, unlocks and gold

Status: Accepted

## Context

Members want to see each other as characters: a picture of their own (a photo or a portrait
painted from it), a free choice of emoji, a profile with what someone has done and a short
description of them, and levels that are worth something. Self-hosters configure one AI provider;
not every provider can create images, and a selfie is personal data. Party play (bosses, cursed
quests, swaps) follows in [ADR 0013](0013-party-play.md), classes, items and pets in
[ADR 0014](0014-character.md).

## Decision

### Avatar

- **Emoji or picture.** `avatar_icon` holds any single emoji (the app shows a full emoji picker);
  the old icon keys (`fox`, `owl`, …) stay valid and are shown as their emoji. A picture, when
  set, takes precedence over the emoji; without either the app shows initials.
- **Picture upload.** The app crops a photo to a square, scales it to 512 px and uploads it as
  JPEG (`PUT /me/avatar`, at most 1 MB). The server stores it in the database (table `avatars`,
  one row per user, a revision number for caching) without metadata (EXIF with the location, XMP,
  comments) and serves it only to members of the same
  party (`GET /users/{id}/avatar`).
- **Painted portrait when possible.** If an image model is configured
  (`QUESTHOLD_AI_IMAGE_MODEL`, OpenRouter's Images API on the OpenAI-compatible provider), the
  server paints a portrait from the photo in the party's narrative style in the background: the
  photo is shown meanwhile (`avatar_status = painting`), the portrait then replaces it (`ready`).
  If painting fails or no image model is set, the photo stays (`photo`). The photo is not kept
  once the portrait exists; the app says before the upload that the photo goes to the provider.
  At most three portraits per user and day; each counts towards the party's daily AI limit.

### Hero profiles

- `GET /party/members/{id}/profile` gives a member's character with statistics (quests completed,
  quests helped with, favourite chores, day streaks), badges and a description.
  `GET /party/members/{id}/deeds` pages through the quests they completed or helped with, newest
  first: their personal chronicle.
- **Description by the AI, at most once a day.** Written in the party's narrative style from the
  statistics and the latest deeds, in the viewer's language, stored per member and language. A
  profile view that finds none for today starts writing one in the background and returns the
  previous one meanwhile (`description_pending: true`). Without AI, or when the limit is reached,
  a template text built from the statistics is used.
- `GET /party/stats?days=7`: XP, quests completed and quests helped per member over the last days,
  for the load distribution in the party view. No ranking, no judgement.

### What levels unlock

Unlocks and badges are derived from XP and the XP awards and never stored, so the numbers can be
tuned without a migration (they are listed in [game mechanics](../game-mechanics.md)).

- **Frames** around the avatar, visible to the whole party, from level 5 on.
- **App themes**, a colour palette for the member's own app; only the app applies them.
- **Badges** for milestones (first quest, 10/50/100/500 quests, helping, epic quests, day streaks).
- **Epithet** from level 5: a short name the member gives themselves (“the Unwashed”), at most
  40 characters, shown with their name and used in the chronicle and the AI descriptions.
- **Quest style** from level 12: the creator may tell a quest's story in another narrative preset
  than the party's (`style_preset` on the quest).

### Gold

- Gold is the spendable currency; XP and levels never go down. `users.gold` is the balance, changed
  only inside the transaction that causes it.
- Earned: the XP of every award (completer and helpers), plus 10 % (rounded up) for helpers, plus
  bounties. Spent: party rewards, bounties, and what [ADR 0013](0013-party-play.md) and
  [ADR 0014](0014-character.md) add.
- **Party rewards.** Admins define rewards: a title, an optional description, a price in gold and
  an optional minimum level. A member redeems one; the feed shows it (`reward_redeemed`) and admins
  get a notification. Admins can undo a redemption, which refunds the gold. Rewards are archived,
  not deleted, so the history stays readable.
- **Bounties.** Any member can put gold on an open quest (`POST /quests/{id}/bounty`) and take
  their own stake back while it is open. Whoever completes the quest gets the whole bounty;
  deleting the quest refunds every stake.

### Notifications

A new setting `party` (on by default) covers party events: redeemed rewards (to admins) and what
later ADRs add. Its push carries `activity_id` or another id; the app fetches the details.

## Consequences

- Migration `0005_heroes`: `avatars`, `hero_descriptions`, `rewards`, `redemptions`, `bounties`,
  new columns `users.avatar_frame`, `users.epithet`, `users.gold` (starting at the user's XP),
  `users.notify_party`, `quests.style_preset`.
- The app needs an emoji picker (`androidx.emoji2:emoji2-emojipicker`); avatars are fetched with
  the access token and cached by revision. The app crops photos to their centre square, without a
  crop editor.
- Image generation is tied to OpenRouter's Images API; other providers get photos only.
- Badge and streak computation reads a member's XP awards; fine for households, revisit if a
  member ever has many thousands of completions.
