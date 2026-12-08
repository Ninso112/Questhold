# Questhold

[![Server CI](https://github.com/Ninso112/Questhold/actions/workflows/ci-server.yml/badge.svg)](https://github.com/Ninso112/Questhold/actions/workflows/ci-server.yml)
[![Android CI](https://github.com/Ninso112/Questhold/actions/workflows/ci-android.yml/badge.svg)](https://github.com/Ninso112/Questhold/actions/workflows/ci-android.yml)
[![Nightly](https://github.com/Ninso112/Questhold/actions/workflows/nightly.yml/badge.svg)](https://github.com/Ninso112/Questhold/releases/tag/nightly)
[![License: GPL-3.0-or-later](https://img.shields.io/badge/license-GPL--3.0--or--later-blue.svg)](LICENSE)

**An AI-powered to-do RPG for households.** Add your chores, and Questhold turns them into
quests with short, funny stories. Complete quests, earn XP, level up, and see how the rest of
your party is doing.

> Status: early development. A test build of the Android app is available as
> [latest nightly APK](https://github.com/Ninso112/Questhold/releases/download/nightly/questhold-nightly.apk)
> once the signing secrets are set up; it may break at any time.

## Features (planned for v0.1)

- One-off and recurring tasks, turned into quests by an AI storyteller
- XP, levels, titles and streaks for every household member
- Shared party with invite codes, activity feed and a nightly "Chronicle of the Day"
- Configurable narration style (presets or your own instructions)
- Push notifications, offline support, Material 3 Expressive Android app
- Self-hosted server (Rust, SQLite) with a one-command installer
- English and German, easy to add more languages

## Screenshots

_Coming soon._

## Repository layout

| Path       | Contents                                      |
|------------|-----------------------------------------------|
| `server/`  | Backend (Rust, Axum, SQLx, SQLite)            |
| `android/` | Android client (Kotlin, Jetpack Compose)      |
| `api/`     | OpenAPI specification, the API contract       |
| `docs/`    | Architecture, decisions (ADRs), guides        |

## Building

See [CONTRIBUTING.md](CONTRIBUTING.md) for build, test and lint commands.

## Self-hosting

On a fresh Debian, Ubuntu, Fedora or Arch server, the installer sets up everything: the server
(native with systemd, or Docker Compose), HTTPS with Caddy, the firewall and the first admin.

```sh
curl -fsSL https://raw.githubusercontent.com/Ninso112/Questhold/main/installer.sh | sudo bash
```

Safer: download it from a release with its checksum, check it, read it, then run it.

```sh
base=https://github.com/Ninso112/Questhold/releases/latest/download   # before v0.1.0: …/download/nightly
curl -fsSLO "$base/installer.sh" -O "$base/SHA256SUMS"
sha256sum -c --ignore-missing SHA256SUMS
less installer.sh
sudo bash installer.sh
```

Updates, uninstalling and unattended installs: see [docs/installer.md](docs/installer.md).

## License

Questhold is free software, licensed under the
[GNU General Public License v3.0 or later](LICENSE).
