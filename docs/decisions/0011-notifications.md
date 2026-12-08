# 0011: Notifications: push as a signal, polling as fallback

- Status: Accepted
- Date: 2026-12-08

## Context

Members want to hear when a quest is theirs, when the party gets something done and when the
evening chronicle is written, and to be reminded of due quests. Questhold is self-hosted: not every
server has a Firebase project, not every phone has Google Play services, and forks build their own
APK. All of this must work from one APK.

## Decision

- **Reminders are local.** The app schedules an alarm per due quest of the user (date-only quests
  at 09:00) after every sync and after a reboot. It uses exact alarms when the user allows them,
  otherwise inexact ones that Doze may delay a little. They work offline.
- **A push only says "something changed".** The server sends `type` plus an id (`quest_id` or
  `day`) through the FCM HTTP v1 API, no text and no personal data. The app then fetches the latest
  state and builds the notification itself, in the user's language. Push and polling therefore run
  the same code: compare quests, feed and chronicles with what the device last saw and notify about
  the difference. Nothing is shown twice, and a missed push is caught by the next check.
- **Polling is the fallback.** Without FCM (no Firebase config in the build, no Play services, or no
  credentials on the server, which `GET /meta` tells by `push_providers`) WorkManager checks about
  every 30 minutes; with FCM every few hours as a safety net.
- **Settings live on the server**, so the server skips pushes the user does not want; Android also
  gets one notification channel per type, which users can tune in the system settings.
- **The server stays small.** A `PushSender` trait with one FCM implementation (service-account
  JWT signed with `ring`, access token cached for 50 minutes); tokens reported as unregistered are
  deleted. Firebase is initialized on Android from values read out of `google-services.json` at
  build time, without the Google services Gradle plugin; the file is never committed.

## Consequences

- Builds without Firebase, and phones without Play services, still notify, just later.
- The server and the APK must use the same Firebase project (documented in
  [notifications](../notifications.md)).
- A push costs one sync request per device; for a household this is negligible.
