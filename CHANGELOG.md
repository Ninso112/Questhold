# Changelog

All notable changes to this project are documented in this file.

The format is based on [Keep a Changelog](https://keepachangelog.com/en/1.1.0/),
and this project adheres to [Semantic Versioning](https://semver.org/spec/v2.0.0.html).

## [Unreleased]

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
- `installer.sh`: guided server setup on Debian/Ubuntu, Fedora and Arch (native with a hardened
  systemd unit and checksum-verified binary, or Docker Compose), free-port detection, DNS check,
  Caddy with HTTPS or a snippet for an existing nginx/Caddy, firewall, generated secrets, AI and
  Firebase settings, first admin account; update with database backup and rollback, uninstall,
  unattended mode, English and German. Tested in containers in CI.
- Nightly workflow: a signed release APK of every `main` commit under the `nightly` tag; CodeQL
  analysis for Rust and the workflows; Compose UI tests on an emulator on `main`.
