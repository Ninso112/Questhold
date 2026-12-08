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
