# 0009: Android app architecture

- Status: Accepted
- Date: 2026-12-08

## Context

The roadmap asks for Kotlin, Jetpack Compose with Material 3 Expressive, MVVM/UDF, Hilt,
Retrofit or Ktor, kotlinx.serialization, Room, a server address chosen at first start and a
per-app language picker.

## Decision

- **One activity** (`MainActivity`, an `AppCompatActivity` so that
  `AppCompatDelegate.setApplicationLocales` also works below Android 13). `RootViewModel` derives
  the app state (no server, signed out, signed in) from the stored server and session; each state
  shows its own part of the UI, so signing in or out needs no navigation code.
- **Navigation 3** (`androidx.navigation3`) for the screens inside a state, with the ViewModel
  store decorator so each screen keeps its own ViewModel.
- **Retrofit + OkHttp + kotlinx.serialization.** Retrofit has a placeholder base URL; an
  interceptor sends requests to the configured server and adds `Accept-Language` (the server
  localises its errors) and the access token. The token is only sent to the configured server.
  An OkHttp `Authenticator` rotates tokens once on 401; concurrent requests share one refresh, and
  an invalid refresh token signs the user out.
- **Tokens** are stored in DataStore, encrypted with an AES-GCM key in the Android Keystore
  (Jetpack Security Crypto is deprecated). If the key is gone, the user is simply signed out.
  Backups exclude all app data.
- **HTTPS only** in release builds; debug builds allow plain HTTP for local servers.
- **Server compatibility** is checked before an address is saved (`/api/v1/meta`): API version and
  `min_app_version_code` decide between "update the app" and "ask the admin to update the server".
- **Storage behind small interfaces** (`ServerStore`, `TokenStore`) so repository, token rotation
  and ViewModels are unit-tested on the JVM against `MockWebServer`.
- Room arrives with the offline quest cache (phase 7).

## Consequences

- Dagger 2.61 pins `kotlin-metadata-jvm` 2.3, which cannot read Kotlin 2.5 metadata; the build
  adds the current version to the KSP classpath until Dagger catches up.
