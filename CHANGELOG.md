# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

## [0.2.0] - 2026-12-09

A cleanup release: an audit of the whole project ([docs/audit-2026-12.md](docs/audit-2026-12.md))
and what it approved. The API stays v1 and only grew; apps of v0.1.x keep working.

### Added

- Game systems per party: admins switch gold and rewards, the weekly boss, cursed quests, quest
  swaps, item drops, pets, talents and potions, duels, the adventure, rooms, the shopping list,
  achievements, painted portraits and the chronicle on and off. Turning one off deletes nothing.
  New parties start from a profile: simple, standard or everything; existing parties keep
  everything on.
- `GET /party/duels`, so a party with duels but without the adventure sees its duels.
- App: an account screen (change the password, leave the party, delete the account), a password
  reset with a code on the sign-in screen, party administration (open invites, members' roles,
  removing members, reset codes), editing rewards, renaming rooms and the proof photo on a quest.

### Changed

- Balance:
  - Bonus gold comes from the award before the XP bonus, so it is at most double, as documented.
  - Helpers named at completion get half the base XP (at least 1) and gold alike, no longer the
    full XP and 10 % more gold.
  - Beyond 600 quest XP in a member's day, awards pay a quarter, gold alike.
  - Quests are cursed three days after their due date (after creation without one), and the
    quest's creator gets no curse bonus.
  - A pet's species is fixed once adopted.
- Faster server: indexes for the scheduler and caps, the party's XP as a running total, quest pages
  and swap offers in a fixed number of queries, one AI request for all languages of a party's boss,
  chapter, chronicle and weekly review, daily cleanup of expired tokens, codes and old records,
  and idle parties are left alone.
- Faster app: photos and avatars are processed off the main thread, the household tab lays out
  lazily, Compose skips unchanged API models, and the release build ships a Baseline Profile.
- The `reset-password` command prints the code without repeating the user name.

### Fixed

- The shopping errand cap, the daily portrait limit and the rest-day check of curses count the
  party's local day instead of UTC.
- Rate limits with longer windows were reset early when the limiter cleaned up.
- A refresh whose answer got lost can be retried for 30 seconds instead of signing the user out.
- Releases publish only the named build files (v0.1.2 also listed a Docker build record and a
  duplicate server binary).

### Security

- Party admins can no longer issue a reset code for the server admin.
- Uploaded pictures are stripped of their metadata (EXIF, location).
- Rate limits for password changes, token refreshes, joining a party, uploads and private links.
- The installer's nginx snippet keeps private calendar and board links out of the access log.
- `docs/self-hosting.md` says who may do what, and that backups are not encrypted.

## [0.1.2] - 2026-12-09

### Added

- Household tab: a shared shopping list (2 XP and 1 gold per item, up to 20 XP a day), rooms that
  grow dusty and wild until a quest in them is done, quest templates and a maintenance catalogue.
- Quests can have steps that several members check off (XP is shared by steps), a photo as proof
  (10 % more XP), a quest they wait for and a time window.
- Rest days keep a member's streak and spare their quests the curse.
- Adventure: seasons with reward tiers, a never-ending party campaign, weekly guild orders,
  party buildings, rare events and duels with a gold stake.
- Perks: talents, consumable potions and charms, a daily wheel of fortune, pet abilities and a
  combo bonus for quests in a row.
- Praise: reactions with a gold tip on feed entries, and thank-you cards.
- Achievements tell a short story once earned.
- A private link per member: an iCalendar subscription of due quests and a read-only kitchen
  board for a tablet.
- Monthly statistics per member and category.

## [0.1.1] - 2026-12-09

### Added

- Automatic updates: the installer sets up a daily timer that updates the server when a new
  version of its channel is out, with backup and rollback (`QUESTHOLD_AUTO_UPDATE`).
- Daily database backups on the server, optionally uploaded to a WebDAV folder; the server admin
  sets them up in the app and can back up at once.

### Fixed

- Uploading a profile picture with an image model configured hung until the database gave up,
  and the app reported no connection: the AI quota is now reserved before the upload's write
  transaction.

## [0.1.0] - 2026-12-09

### Added

- Project foundation: repository layout, server and Android skeletons, CI workflows.
- Data model and API v1 specification (`docs/data-model.md`, `api/openapi.yaml`).
- Server: accounts with invite codes and setup code, rotating refresh tokens, parties with
  admin roles and password-reset codes, quests with optional accepting, completion with
  helpers, XP and levels, activity feed, localized error messages (English, German).
- AI quest stories with Anthropic or any OpenAI-compatible endpoint (OpenRouter, Ollama, …),
  generated in the background with retries, validation, XP clamping, template fallback and daily
  limits; six narrative style presets, per-party styles with history, preview and retelling.
- Recurring quests (RRULE subset: daily, weekly with weekdays, monthly, every N) with streaks; the
  next occurrence appears on completion, missed ones are moved forward by the scheduler.
- Nightly chronicle per party and language at a configurable local time, in the party's
  narrative style, with template fallback, an optional skip on empty days, history and preview.
- Android app foundation: Material 3 Expressive theme with dynamic color, server setup with
  compatibility check, sign-in and registration with invite or setup code, encrypted session with
  automatic token rotation, per-app language (English, German).
- Android app features: party setup (found or join), quest log with filters, quest editor with
  difficulty, assignee, due date and repeat rules, quest detail with story, accepting, completion
  with helpers and a level-up celebration, profile with avatar and level, party feed, chronicle,
  chronicle settings and narrative style settings with previews (party admins).
- Offline cache (Room) for quests, profile, feed and chronicles; quests completed offline are
  queued and sent by WorkManager once the device is online again.
- Notifications: due-date reminders scheduled on the device (exact alarms when allowed), new
  quests, completions, level-ups and the evening chronicle, each with its own Android channel and
  switch in the profile. Pushes through Firebase Cloud Messaging when the server and the APK are
  configured for it, otherwise the app polls in the background; device registration API.
- Heroes: profile pictures from a photo, painted into a portrait by an image model if one is
  configured; any emoji as avatar; hero profiles with statistics, day streaks, badges, a class
  from the kind of chores done, a showcase of items and a daily AI description; a member's deeds
  and the party's load distribution.
- Levels unlock avatar frames, app themes, an epithet (level 5), a quest's own narrative style
  (level 12) and a free weekly streak shield (level 10).
- Gold earned with XP (helpers get 10 % more): party rewards set by admins and redeemed by
  members, bounties on quests, streak shields, a shop of cosmetic items and food for a pet.
- Party play: a weekly boss defeated by the party's XP, a party level with its own titles and
  banners, quests that are cursed after three unclaimed days and pay more, a weekly review on
  Sundays, quest swaps between members, item drops on completion and pets whose mood follows
  the party's activity. The app shows all of it in the hero tab, with its own notification
  channel for bosses, swaps and redeemed rewards.
- `installer.sh`: guided server setup on Debian/Ubuntu, Fedora and Arch (native with a hardened
  systemd unit and checksum-verified binary, or Docker Compose), free-port detection, DNS check,
  Caddy with HTTPS or a snippet for an existing nginx/Caddy, firewall, generated secrets, AI and
  Firebase settings, first admin account; update with database backup and rollback, uninstall,
  unattended mode, English and German. Tested in containers in CI.
- In-app updates from GitHub releases: stable or nightly channel, release notes, download with
  progress, SHA-256 check against the release's `SHA256SUMS`, installation through the package
  installer (without a confirmation on Android 12+ where allowed), background checks on Wi-Fi,
  optional automatic download; the app warns when it is too old for the server or the server is
  too old for it.
- Release workflow: every `main` commit as the `nightly` pre-release, every tag `vX.Y.Z` as a
  release after all checks passed, with a signed APK, server binaries, `installer.sh`,
  `SHA256SUMS`, build provenance, the CHANGELOG section as notes and the multi-arch image
  `ghcr.io/ninso112/questhold-server`; CodeQL analysis for Rust and the workflows; Compose UI tests
  on an emulator on `main`.
- Documentation for self-hosting, app updates and releases; README screenshots recorded from the
  real app (Robolectric and Roborazzi).

### Fixed

- The party list in the profile shows each member's name.
