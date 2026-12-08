# Translating Questhold

Questhold ships in English and German. Adding a language needs no code changes.

## Server

Server texts (API error messages, later push notifications and fallback stories) use
[Fluent](https://projectfluent.org/).

1. Copy `server/locales/en/` to `server/locales/<lang>/`, where `<lang>` is a language tag
   such as `fr` or `pt-BR`.
2. Translate every message. Keep the message ids (left of `=`) unchanged.
3. Build and test: `cargo test` checks that every language has every message.

Narrative style presets in `server/styles/*.toml` have a `name` and `description` per language;
add yours. Template stories (`[fallback.<lang>]`) are needed at least in `fantasy-parody.toml`;
other presets fall back to it.

The server picks up every directory under `server/locales/` automatically and reports it in
`GET /api/v1/meta` (`languages`). Users can then choose it as their locale.

## Android app

1. Create `android/app/src/main/res/values-<lang>/strings.xml` with all strings from
   `values/strings.xml` (except those marked `translatable="false"`).
2. Keep placeholders such as `%1$s` and every plural quantity your language needs.
3. Check: `python3 scripts/check-android-translations.py android`

The in-app language list is generated from the resource folders at build time
(`BuildConfig.LANGUAGES`), and so is Android's per-app language list (`generateLocaleConfig`).
