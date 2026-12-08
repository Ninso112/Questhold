# Notifications

Questhold notifies about new quests for you, quests completed and level-ups in your party, and the
evening chronicle, and reminds you of due quests. Each type can be switched off in the app's
profile; Android also shows one notification channel per type in the system settings.

How it works is described in [ADR 0011](decisions/0011-notifications.md). In short: reminders are
scheduled on the phone, everything else arrives by push when Firebase is set up, and by polling
(about every 30 minutes) when it is not. Push is optional.

## Setting up push (Firebase Cloud Messaging)

Push needs a Firebase project. The **server and the APK must use the same project**: the server can
only reach devices whose app was built with that project's `google-services.json`.

1. Create a project in the [Firebase console](https://console.firebase.google.com/) and add an
   Android app with the package name `app.questhold`.
2. Download its `google-services.json`. Do not commit it (it is in `.gitignore`).
   - Local builds: put it at `android/app/google-services.json`.
   - CI: store it base64-encoded as the secret `GOOGLE_SERVICES_JSON_BASE64`
     (`gh secret set GOOGLE_SERVICES_JSON_BASE64 < <(base64 -w0 google-services.json)`); the
     nightly workflow writes it before building.
3. In *Project settings → Service accounts*, generate a private key. Give it to the server as
   `QUESTHOLD_FCM_CREDENTIALS=/path/to/key.json` or its content as
   `QUESTHOLD_FCM_CREDENTIALS_JSON`. Keep it secret: it can send pushes to all your users.
4. Restart the server. `GET /api/v1/meta` now lists `"push_providers": ["fcm"]`, and the app
   registers the device the next time it opens.

Builds without `google-services.json` (forks, F-Droid style builds) and phones without Google Play
services poll instead; nothing else changes.

## What a push contains

Only a type and an id, for example `{"type": "quest_completed", "quest_id": "…"}`. Types:
`quest_assigned`, `quest_completed`, `level_up` (with `quest_id`) and `chronicle` (with `day`).
The app fetches the details over the API and writes the text itself, in the user's language.

## Reminders

Reminders come at the due time, or at 09:00 for quests with only a due date. Android may delay
them by a few minutes unless the app may set exact alarms; the profile offers a button for that
when it is not allowed.
