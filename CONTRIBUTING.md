# Contributing to Questhold

Thanks for your interest! Bug reports, ideas and pull requests are welcome.

## Ground rules

- Be kind. This project follows the [Code of Conduct](CODE_OF_CONDUCT.md).
- Code, comments, commit messages and docs are written in English.
- Commit messages and PR titles follow [Conventional Commits](https://www.conventionalcommits.org/)
  (`feat:`, `fix:`, `docs:`, `chore:`, `refactor:`, `test:`, `ci:` …).
- Every source file starts with an SPDX header:
  ```
  SPDX-FileCopyrightText: 2026 Questhold contributors
  SPDX-License-Identifier: GPL-3.0-or-later
  ```
- Never commit secrets, API keys, keystores or `google-services.json`.
- Larger design decisions are recorded as ADRs in [`docs/decisions/`](docs/decisions/).
- The API contract lives in [`api/openapi.yaml`](api/openapi.yaml). Change it together with the code.

## Server (`server/`)

Requirements: a recent stable Rust toolchain and [sqlx-cli](https://crates.io/crates/sqlx-cli)
(`cargo install sqlx-cli --no-default-features --features sqlite`).

SQL queries are checked at compile time against a development database:

```sh
cd server
cp .env.example .env                        # set QUESTHOLD_JWT_SECRET, uncomment DATABASE_URL
sqlx database create && sqlx migrate run    # creates dev.db
cargo run                                   # prints a setup code for the first account
```

After changing SQL or migrations, refresh the offline metadata used by CI and Docker:

```sh
cargo sqlx prepare -- --all-targets         # commit the .sqlx/ changes
```

Checks:

```sh
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
cargo deny check                            # needs cargo-deny
```

## Android (`android/`)

Requirements: JDK 21 and the Android SDK (`ANDROID_HOME` set).

```sh
cd android
./gradlew assembleDebug
./gradlew lint ktlintCheck detekt testDebugUnitTest
./gradlew connectedDebugAndroidTest   # Compose UI tests, needs a running emulator or device
```

Which classes Compose treats as stable is set in `app/compose-stability.conf` (API models, lists,
`java.time`). `./gradlew :app:compileDebugKotlin --rerun -Pquesthold.composeReports` writes the
compiler's stability reports to `app/build/compose-reports`.

Release builds only talk to servers over HTTPS. Debug builds also accept plain HTTP, so the
emulator can reach a local server at `http://10.0.2.2:8080`.

## Repository checks

```sh
shellcheck $(git ls-files '*.sh')
reuse lint
```

## Versions

Questhold follows [Semantic Versioning](https://semver.org/): from v0.2.0 on, new features come in
minor versions (0.3.0), fixes only in patch versions (0.2.1). API v1 only ever grows: fields and
endpoints are added, never renamed or removed, so older apps keep working with a newer server.
Every change goes under `## [Unreleased]` in `CHANGELOG.md`; how a release is cut is in
[docs/ci.md](docs/ci.md#releases).

## Pull requests

1. Fork and create a branch.
2. Keep changes focused; add tests for new logic.
3. Make sure all checks above pass.
4. Fill in the PR template.
