# Questhold

[![Server CI](https://github.com/Ninso112/Questhold/actions/workflows/ci-server.yml/badge.svg)](https://github.com/Ninso112/Questhold/actions/workflows/ci-server.yml)
[![Android CI](https://github.com/Ninso112/Questhold/actions/workflows/ci-android.yml/badge.svg)](https://github.com/Ninso112/Questhold/actions/workflows/ci-android.yml)
[![Release](https://img.shields.io/github/v/release/Ninso112/Questhold?sort=semver)](https://github.com/Ninso112/Questhold/releases/latest)
[![Nightly](https://github.com/Ninso112/Questhold/actions/workflows/release.yml/badge.svg?branch=main)](https://github.com/Ninso112/Questhold/releases/tag/nightly)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

**An AI-powered to-do RPG for households.** Add your chores, and Questhold turns them into
quests with short, funny stories. Complete quests, earn XP, level up, and see how the rest of
your party is doing.

## Download

- **Android app:** the APK of the [latest release](https://github.com/Ninso112/Questhold/releases/latest),
  or the [latest nightly APK](https://github.com/Ninso112/Questhold/releases/download/nightly/questhold-nightly.apk)
  built from `main` (newest, may break). The app updates itself from here ([how](docs/updates.md)).
- **Server:** see [quickstart](#quickstart).

Every release file is listed in the release's `SHA256SUMS` and carries a build provenance
attestation (`gh attestation verify <file> --repo Ninso112/Questhold`).

## Quickstart

1. **Server.** On a fresh Debian, Ubuntu, Fedora or Arch server, the installer sets up
   everything: the server (native with systemd, or Docker Compose), HTTPS with Caddy, the firewall
   and the first admin. You need a domain pointing at the server and, for AI stories, an
   [Anthropic API key](https://console.anthropic.com/) (or another provider, see [AI stories](docs/ai-stories.md)).

   ```sh
   curl -fsSL https://raw.githubusercontent.com/Ninso112/Questhold/main/installer.sh | sudo bash
   ```

2. **App.** Install the [APK](#download), enter your server's address and sign in with the admin
   account the installer created.
3. **Party.** In *Hero*, create an invite code for each member of your household. They install
   the app and register with it.

Safer than piping into `bash`: download the installer from a release with its checksum, check it,
read it, then run it.

```sh
base=https://github.com/Ninso112/Questhold/releases/latest/download   # before v0.1.0: …/download/nightly
curl -fsSLO "$base/installer.sh" -O "$base/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
less installer.sh
sudo bash installer.sh
```

Updates, uninstalling and unattended installs: [installer](docs/installer.md). Your own Docker
Compose, reverse proxy, push notifications and backups: [self-hosting](docs/self-hosting.md).

## Features

- One-off and recurring tasks, turned into quests by an AI storyteller in a narrative style of
  your choice (presets or your own instructions)
- XP, levels, titles, streaks and badges for every household member; hero profiles with portraits
- A shared party with invite codes, an activity feed with reactions, thank-you cards, a nightly
  "Chronicle of the Day" and a weekly review
- Household helpers: steps, proof photos, a shopping list, rooms, templates and rest days
- Optional game systems, switched per party: gold and rewards, a weekly boss, cursed quests, quest
  swaps, item drops, pets, talents and the wheel of fortune, duels, the adventure (seasons, a
  campaign, guild orders, buildings, events), rooms, the shopping list, achievements, painted
  portraits and the chronicle. New parties start from a profile: simple, standard or everything
  ([how it works](docs/game-mechanics.md))
- Push notifications, offline support, in-app updates, a Material 3 Expressive Android app
- A private calendar link and a kitchen board for a tablet
- Self-hosted server (Rust, SQLite) with a one-command installer, automatic updates and backups
- English and German, easy to add more languages

## Screenshots

<p>
  <img src="docs/screenshots/quests-light.png" width="19%" alt="Quest log with four open quests">
  <img src="docs/screenshots/quest-light.png" width="19%" alt="Quest detail with its story and the complete button">
  <img src="docs/screenshots/feed-light.png" width="19%" alt="Party feed with completions and a level-up">
  <img src="docs/screenshots/chronicle-light.png" width="19%" alt="The chronicle of yesterday">
  <img src="docs/screenshots/hero-light.png" width="19%" alt="Hero profile with level, avatar and party members">
</p>
<p>
  <img src="docs/screenshots/quests-dark.png" width="19%" alt="Quest log in dark mode">
  <img src="docs/screenshots/quest-dark.png" width="19%" alt="Quest detail in dark mode">
  <img src="docs/screenshots/feed-dark.png" width="19%" alt="Party feed in dark mode">
  <img src="docs/screenshots/chronicle-dark.png" width="19%" alt="Chronicle in dark mode">
  <img src="docs/screenshots/hero-dark.png" width="19%" alt="Hero profile in dark mode">
</p>
<p>
  <img src="docs/screenshots/simple-quests-light.png" width="19%" alt="Quest log of a party on the simple profile">
  <img src="docs/screenshots/simple-hero-light.png" width="19%" alt="Hero profile without gold, on the simple profile">
  <img src="docs/screenshots/features-light.png" width="19%" alt="The game systems a party switches on and off">
</p>

Recorded from the real app with sample data
(`./gradlew testDebugUnitTest --tests '*ScreenshotTest*' -Pquesthold.screenshots` in `android/`).

## Repository layout

| Path       | Contents                                      |
|------------|-----------------------------------------------|
| `server/`  | Backend (Rust, Axum, SQLx, SQLite)            |
| `android/` | Android client (Kotlin, Jetpack Compose)      |
| `api/`     | OpenAPI specification, the API contract       |
| `docs/`    | Architecture, decisions (ADRs), guides        |

## Building

See [CONTRIBUTING.md](CONTRIBUTING.md) for build, test and lint commands.

## License

Questhold is free software, licensed under the
[GNU General Public License v3.0 or later](LICENSE).
