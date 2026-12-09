# Continuous integration

All workflows live in `.github/workflows/`. Third-party actions are pinned to a commit SHA with
the version as a comment; Dependabot keeps them up to date.

| Workflow | Runs on | What it does |
|----------|---------|--------------|
| `ci-server.yml` | pull requests, pushes to `main` (changes under `server/`) | fmt, clippy, tests, `cargo deny`, sqlx metadata check, static musl builds (x86_64, aarch64), Docker build |
| `ci-android.yml` | pull requests, pushes to `main` (changes under `android/`) | wrapper validation, translation check, ktlint, detekt, unit tests, Android Lint (SARIF), debug APK artifact (14 days); Compose UI tests, a cold start of the minified build and the Baseline Profile on an emulator on `main` only |
| `ci-repo.yml` | pull requests, pushes to `main` | ShellCheck, REUSE, OpenAPI lint, gitleaks, Conventional Commits PR title |
| `codeql.yml` | pull requests, pushes to `main`, weekly | CodeQL for Rust and the workflows; Kotlin follows once CodeQL supports Kotlin 2.5 (it stops below 2.4.30) |
| `ci-installer.yml` | pull requests, pushes to `main` (changes to `installer.sh` or `server/`) | `installer.sh --unattended` in systemd containers (Debian, Ubuntu, Fedora, Arch) and in Docker mode on the runner: install, health check, first admin, update, uninstall |
| `release.yml` | pushes to `main` that touch `android/`, `server/` or `installer.sh`; tags `vX.Y.Z`; manually | signed APK, server binaries (x86_64, aarch64), `installer.sh` and `SHA256SUMS` with build provenance; on `main` as the pre-release under the fixed `nightly` tag (image `:nightly`), on a tag as release `X.Y.Z` (image `:X.Y.Z` and `:latest`) |

Jobs skipped by a path filter count as successful, so a documentation-only change still passes
every required check.

## Baseline Profile

The emulator job generates the app's Baseline Profile (module `android/baselineprofile`) and
uploads it as the artifact `baseline-profile`. To ship a new one, download it after a change to the
start-up path and commit it as `android/app/src/release/generated/baselineProfiles/`; release
builds pick it up from there. The same job installs the minified `benchmarkRelease` build and
starts it, so an R8 rule that breaks the start fails the job.

## Version numbers

`versionCode` is X·10⁸ + Y·10⁶ + Z·10³ for release `vX.Y.Z`. A nightly adds the number of
commits since the latest tag (at most 999), so it installs over its release and the previous
nightly and sorts before the next release. Its `versionName` is `<latest tag>-nightly+<short SHA>`
(`0.0.0` before the first tag), and its release notes end with a `versionCode: N` line, which the
in-app updater reads ([updates](updates.md)). The formula lives in `release.yml` and
`update/Releases.kt`; change both together.

## Nightly builds

The `nightly` release and tag are replaced on every run; the latest APK is always at
`https://github.com/Ninso112/Questhold/releases/download/nightly/questhold-nightly.apk`.
The same release carries the server binaries the installer uses with `QUESTHOLD_VERSION=nightly`.
The installer test only uses path filters on the workflow itself (it is not a required check).

Without the signing secrets (for example in a fork) the workflow builds a debug APK and keeps it
as a workflow artifact instead of publishing a release.

## Releases

1. Move the changes under `## [Unreleased]` in `CHANGELOG.md` to a new `## [X.Y.Z] - <date>`
   section (leave an empty `## [Unreleased]` above it), set the version in `server/Cargo.toml`
   (`cargo update -p questhold-server` updates `Cargo.lock`) and commit that to `main` as
   `chore: release X.Y.Z`. Features make a minor version, fixes alone a patch version.
2. Tag and push: `git tag -s vX.Y.Z -m "Questhold X.Y.Z" && git push origin vX.Y.Z`.

`release.yml` then runs `ci-server`, `ci-android` (including the emulator tests), `ci-installer`
and `ci-repo` on the tag (they are reusable workflows, without path filters here) and publishes
only if all of them pass. A tag without a CHANGELOG section, or without the signing secrets,
fails before anything is published. The release notes are that CHANGELOG section. After
publishing, the updater's own test runs against the real release files.

Check a download's provenance with `gh attestation verify questhold-X.Y.Z.apk --repo Ninso112/Questhold`.

## Secrets

Set these under *Settings → Secrets and variables → Actions*. They are only read by `release.yml`; the keystore is unpacked into the runner's temporary directory, never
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
