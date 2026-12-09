# 0015: Self-updates and backups

Status: Accepted

## Context

Most Questhold servers run in a household without anyone who looks after them. They should stay
current without someone logging in, and an update, a broken disk or a mistake must never cost the
party its history. Updates already back up the database and roll back on failure
([installer](../installer.md)); what is missing is running them by themselves and keeping copies
somewhere other than the server's own disk.

## Decision

- **Self-updates belong to the installer, not the server.** The server runs unprivileged in a
  hardened unit and cannot replace its own binary or restart itself. The installer sets up a
  systemd timer (`questhold-update.timer`, daily around 04:00 with a random delay of up to an
  hour) that runs a copy of the installer kept in `/usr/local/lib/questhold/installer.sh` with
  `--auto-update`. It compares the installed binary (or image) with the release's `SHA256SUMS`
  and does nothing if they match, so there is no restart without a new version; otherwise it is
  the normal update with backup and rollback. Afterwards it refreshes its own copy from the same
  release. The channel is the one the installation follows (`latest`, `nightly` or a fixed tag;
  a fixed tag never changes). It is asked during installation (default: on) and once on the next
  `--update` of an older installation; `QUESTHOLD_AUTO_UPDATE=yes|no` for unattended runs.
- **Backups belong to the server.** It knows when the database is consistent and can be
  configured from the app. Once a day (after 03:00 UTC, on the first scheduler tick) it writes a
  copy with `VACUUM INTO` to `auto-backups/` next to the database and keeps the newest `keep`
  (default 7). If WebDAV is configured and enabled, it uploads the copy
  (`questhold-YYYYMMDD-HHMMSS.db`) and deletes older Questhold copies there beyond `keep`. The
  result of the last run is stored and shown in the app. "Back up now" runs the same at once and
  doubles as a connection test.
- **Server admin.** Backups concern every party on the server, so only a server admin may change
  them: whoever registered with the setup code; on existing servers the oldest account. Party
  admins are not server admins.
- **The WebDAV password** is stored in the database (the server needs it in clear to log in) and
  never returned by the API; it travels in the backups it protects, to the place it opens anyway.

## Consequences

- Migration `0008_backups`: column `users.server_admin`, table `backup_settings` (one row).
- API: `server_admin` in `Me`; `GET`/`PUT /admin/backup`, `POST /admin/backup/run`.
- Restoring stays manual: stop the server, copy a backup over `questhold.db`, start it
  ([installer docs](../installer.md#backups)).
- Docker installations get the timer too where the host runs systemd.
