# App updates

Questhold is not in the Play Store, so the app updates itself from the GitHub releases of the
repository it was built from (`BuildConfig.UPDATE_REPO`, set by CI to the building repository;
locally `-PupdateRepo=owner/repo`). Only release builds update; debug builds carry another
signature and could not install a release anyway.

**Channels.** *Stable* (default) follows the latest release `vX.Y.Z`. *Nightly* follows the
pre-release under the `nightly` tag, rebuilt on every change to `main`; its `versionCode` is in a
`versionCode: N` line of its release notes ([version numbers](ci.md#version-numbers)).

**Checking.** At app start at most every six hours, and every twelve hours in the background
(WorkManager, Wi-Fi only by default). A newer version shows its release notes with *Update* and
*Later*; *Later* hides that version until a newer one appears or the user checks by hand
(*Profile → App updates → Check for updates now*). Failed checks (offline, GitHub's rate limit)
stay quiet and are retried later.

**Installing.** The APK is downloaded with a progress notification and checked against the
release's `SHA256SUMS`; a release without checksums is never offered, a mismatch is never
installed. The first time, Android has to allow Questhold to install apps: the app explains this
and opens the setting. The APK is then installed through a `PackageInstaller` session. From
Android 12 on, updates of an app that installed itself go through without a confirmation where
Android allows it; otherwise Android shows its usual dialog.

**Settings** (*Profile → App updates*): automatic check, channel, Wi-Fi only, automatic download.

**Server compatibility.** At start the app also asks the server for `api_version` and
`min_app_version_code` (`/api/v1/meta`). If the app is too old it says so and checks for an
update at once; if the server is too old, it tells the user to ask their admin to update it.

The release workflow tests the updater against the release it just published
(`ReleasesTest`, run with `-Pquesthold.liveTest`).
