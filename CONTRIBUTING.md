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

Requirements: a recent stable Rust toolchain.

```sh
cd server
cargo run                                   # starts on 127.0.0.1:8080, see /healthz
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
```

## Repository checks

```sh
shellcheck $(git ls-files '*.sh')
reuse lint
```

## Pull requests

1. Fork and create a branch.
2. Keep changes focused; add tests for new logic.
3. Make sure all checks above pass.
4. Fill in the PR template.
