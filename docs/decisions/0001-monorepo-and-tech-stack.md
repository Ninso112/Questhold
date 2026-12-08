# 0001: Monorepo and tech stack

Status: Accepted

## Context

Questhold has a self-hosted server and an Android client that share one API contract.
Self-hosters should be able to run the server on a small machine with minimal setup.

## Decision

- One repository: `server/`, `android/`, `api/`, `docs/`, `.github/`.
- Server: Rust (stable, edition 2024) with Axum, Tokio and SQLx. SQLite is the default
  database; SQL stays portable so PostgreSQL can be added later. Logging with `tracing`.
- The OpenAPI file `api/openapi.yaml` is the single source of truth for the API.
- Android: Kotlin, Jetpack Compose, Material 3 Expressive, Hilt, Room, kotlinx.serialization.
  minSdk 26, targetSdk latest. Gradle with a version catalog and the wrapper checked in.
- Releases ship static musl binaries (x86_64, aarch64), a Docker image and one APK flavor.

## Consequences

- Server and client changes to the API can land in one pull request.
- CI uses path filters so unrelated parts are not rebuilt.
- SQLite-specific SQL features must be avoided or isolated.
