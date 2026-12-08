# Continuous integration

All workflows live in `.github/workflows/`. Third-party actions are pinned to a commit SHA with
the version as a comment; Dependabot keeps them up to date.

| Workflow | Runs on | What it does |
|----------|---------|--------------|
| `ci-server.yml` | pull requests, pushes to `main` (changes under `server/`) | fmt, clippy, tests, `cargo deny`, sqlx metadata check, static musl builds (x86_64, aarch64), Docker build |
| `ci-android.yml` | pull requests, pushes to `main` (changes under `android/`) | wrapper validation, translation check, ktlint, detekt, unit tests, Android Lint (SARIF), debug APK artifact (14 days); Compose UI tests on an emulator on `main` only |
| `ci-repo.yml` | pull requests, pushes to `main` | ShellCheck, REUSE, OpenAPI lint, gitleaks, Conventional Commits PR title |
| `codeql.yml` | pull requests, pushes to `main`, weekly | CodeQL for Rust and the workflows; Kotlin follows once CodeQL supports Kotlin 2.5 (it stops below 2.4.30) |
| `ci-installer.yml` | pull requests, pushes to `main` (changes to `installer.sh` or `server/`) | `installer.sh --unattended` in systemd containers (Debian, Ubuntu, Fedora, Arch) and in Docker mode on the runner: install, health check, first admin, update, uninstall |
| `nightly.yml` | pushes to `main` that touch `android/` or `server/`, manually | signed release APK, server binaries (x86_64, aarch64) with `SHA256SUMS` as pre-release under the fixed `nightly` tag; image `ghcr.io/<owner>/questhold-server:nightly` |

Jobs skipped by a path filter count as successful, so a documentation-only change still passes
every required check.

## Nightly builds

The nightly APK has `versionName` `<latest tag>-nightly+<short SHA>` (`0.0.0` before the first
tag) and the workflow run number as `versionCode`, so each nightly installs over the previous one.
The `nightly` release and tag are replaced on every run; the latest APK is always at
`https://github.com/Ninso112/Questhold/releases/download/nightly/questhold-nightly.apk`.
The same release carries the server binaries the installer uses with `QUESTHOLD_VERSION=nightly`.
The installer test only uses path filters on the workflow itself (it is not a required check).

Without the signing secrets (for example in a fork) the workflow builds a debug APK and keeps it
as a workflow artifact instead of publishing a release.

## Secrets

Set these under *Settings → Secrets and variables → Actions*. They are only read by `nightly.yml`
(and later `release.yml`); the keystore is unpacked into the runner's temporary directory, never
logged, and deleted at the end of the job.

| Secret | Content |
|--------|---------|
| `ANDROID_KEYSTORE_BASE64` | the release keystore, base64-encoded |
| `ANDROID_KEYSTORE_PASSWORD` | the keystore password |
| `ANDROID_KEY_ALIAS` | the key alias inside the keystore |
| `ANDROID_KEY_PASSWORD` | the key password |
| `GOOGLE_SERVICES_JSON_BASE64` | Firebase `google-services.json`, base64-encoded; without it the APK polls instead of receiving pushes ([notifications](notifications.md)) |

### Creating the keystore

Create it once and keep a backup outside the repository: an app signed with a lost key can no
longer be updated in place.

```sh
keytool -genkeypair -v -keystore questhold-release.jks -storetype PKCS12 \
  -keyalg RSA -keysize 4096 -validity 10000 -alias questhold
base64 -w0 questhold-release.jks   # value for ANDROID_KEYSTORE_BASE64
```

With `gh`:

```sh
gh secret set ANDROID_KEYSTORE_BASE64 < <(base64 -w0 questhold-release.jks)
gh secret set ANDROID_KEYSTORE_PASSWORD
gh secret set ANDROID_KEY_ALIAS --body questhold
gh secret set ANDROID_KEY_PASSWORD
```

To sign a release build locally, export `ANDROID_KEYSTORE_PATH`, `ANDROID_KEYSTORE_PASSWORD`,
`ANDROID_KEY_ALIAS` and `ANDROID_KEY_PASSWORD` before `./gradlew assembleRelease`.

## Branch protection

These checks should be required on `main`:

- `server-check`, `deny`, `build (x86_64-unknown-linux-musl)`, `build (aarch64-unknown-linux-musl)`, `docker`
- `android-check`
- `shellcheck`, `reuse`, `openapi`, `gitleaks`, `pr-title`
- `analyze (rust)`, `analyze (actions)`

To set them up with `gh`:

```sh
gh api -X PUT repos/Ninso112/Questhold/branches/main/protection --input - <<'JSON'
{
  "required_status_checks": {
    "strict": true,
    "contexts": [
      "server-check", "deny", "build (x86_64-unknown-linux-musl)",
      "build (aarch64-unknown-linux-musl)", "docker", "android-check",
      "shellcheck", "reuse", "openapi", "gitleaks", "pr-title",
      "analyze (rust)", "analyze (actions)"
    ]
  },
  "enforce_admins": false,
  "required_pull_request_reviews": null,
  "restrictions": null
}
JSON
```

`enforce_admins` stays off so that maintainers can still push directly to `main`.
