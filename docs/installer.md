# Installer

`installer.sh` sets up a Questhold server on a fresh Linux machine. It supports Debian and
Ubuntu, Fedora (and RHEL relatives where Caddy is available), and Arch Linux, on x86_64 and
aarch64. It runs as root, keeps a log in `/var/log/questhold-install.log` and speaks English, or
German when the locale is German (`LANG=de_*`).

```sh
sudo bash installer.sh               # install, or update/uninstall if already installed
sudo bash installer.sh --update      # new version: backup, migrate, roll back on failure
sudo bash installer.sh --uninstall   # remove; asks whether to keep the data
sudo bash installer.sh --unattended  # no questions, answers from environment variables
```

Until the first release (`v0.1.0`) there is no "latest" release yet: install the nightly build
with `QUESTHOLD_VERSION=nightly`.

## What it does

1. Detects the distribution and architecture and installs missing tools (curl, sqlite3, iproute,
   openssl; Caddy or Docker when needed) after showing the list.
2. Asks for the installation type:
   - **native** (default): downloads the release binary for the architecture, verifies it against
     the release's `SHA256SUMS`, creates the system user `questhold` and a hardened systemd unit.
   - **Docker Compose**: installs Docker if missing and runs the image
     `ghcr.io/ninso112/questhold-server`.
3. Suggests the first free port from 8080 on (checked with `ss`).
4. Asks for a domain and checks by DNS whether it points to this server's public address (asked
   from `api.ipify.org`). Without a domain the server is reachable on this machine only or in the
   local network, over plain HTTP.
5. With a domain: installs Caddy with an automatic Let's Encrypt certificate. If something already
   listens on port 80 or 443, its configuration is left alone and the installer writes a snippet
   to `/etc/questhold/`: for an nginx service it offers to install it into `/etc/nginx/conf.d/`,
   for anything else (a Caddy service, or a proxy in Docker) you add the forwarding to
   `127.0.0.1:<port>` yourself.
6. Offers to open ports 80 and 443 (or the server port in LAN mode) in an active ufw or firewalld.
7. Generates the JWT secret and a one-time setup code, asks for the AI provider, the Firebase
   service account (optional, see [notifications](notifications.md)), the default narrative style,
   language and time zone, and writes `/etc/questhold/questhold.env` (mode 600).
8. Starts the server, waits for `/healthz`, and creates the first admin with a party, or prints
   the setup code to register in the app.
9. Asks whether to update automatically (default: yes), see [below](#automatic-updates).

| Path | Content |
|------|---------|
| `/etc/questhold/questhold.env` | server configuration with secrets (see `server/.env.example`) |
| `/etc/questhold/install.conf` | the installer's answers, used by update and uninstall |
| `/opt/questhold/questhold-server` | the binary (native) |
| `/etc/questhold/compose.yaml` | the Compose file (Docker) |
| `/var/lib/questhold/` | the database, `backups/` with the last five update backups, `auto-backups/` with the daily ones |
| `/usr/local/lib/questhold/installer.sh` | the installer copy the update timer runs |

Logs: `journalctl -u questhold` (native) or `docker logs questhold` (Docker).

## Updating

`--update` (or running the installer again) downloads the new version, stops the server, backs up
the database with `sqlite3 .backup`, starts the new version (which migrates the database) and
waits for the health check. If it fails, the previous binary or image and the database backup
are restored. Choose the version with `QUESTHOLD_VERSION` (`latest`, `nightly` or a tag such as
`v0.1.0`); the version installed last is kept otherwise.

### Automatic updates

With automatic updates on, the systemd timer `questhold-update.timer` runs
`installer.sh --auto-update` every day around 04:00 (random delay up to an hour). It compares
the installed binary (or image) with the release of the installation's channel and does nothing
when they match; otherwise it is the update above, with backup and rollback. A fixed tag never
changes, so pin one to stay on it. The run is logged to `/var/log/questhold-install.log` and
`journalctl -u questhold-update`. Installations from before this feature are asked on their next
`--update`; to switch later, run `sudo QUESTHOLD_AUTO_UPDATE=no bash installer.sh --update`
(or `yes`). See [ADR 0015](decisions/0015-self-updates-and-backups.md).

## Backups

The server copies its database every day after 03:00 UTC to `auto-backups/` next to it and keeps
the newest seven. In the app the server admin (whoever registered with the setup code) changes
how many are kept and can add a WebDAV folder (Nextcloud, ownCloud, a NAS …) that receives every
copy; "Back up now" tests the connection. To restore: stop the server, copy a backup over
`questhold.db` (remove `questhold.db-wal` and `-shm`), make it owned by `questhold`, start it.

## Uninstalling

`--uninstall` stops and removes the service, the update timer, the binary or container and the
reverse-proxy site the installer added. It asks whether to keep the database and configuration; without them the
system user is removed too. Installed packages (Caddy, Docker, …) and firewall rules stay.

## Unattended installation

With `--unattended` nothing is asked; every answer comes from an environment variable or its
default. The AI and style variables have the same names as in the server configuration.

| Variable | Default | Meaning |
|----------|---------|---------|
| `QUESTHOLD_INSTALL_MODE` | `native` | `native` or `docker` |
| `QUESTHOLD_VERSION` | `latest` | `latest`, `nightly` or a release tag |
| `QUESTHOLD_PORT` | first free from 8080 | server port; an explicit port that is taken aborts |
| `QUESTHOLD_DOMAIN` | empty | domain for HTTPS with Caddy |
| `QUESTHOLD_LISTEN` | `lan` | without domain: `local` (this machine) or `lan` |
| `QUESTHOLD_FIREWALL` | `yes` | open the ports in an active ufw/firewalld |
| `QUESTHOLD_AI_PROVIDER` | `none` | `anthropic`, `openrouter`, `openai` (compatible) or `none` |
| `QUESTHOLD_AI_API_KEY`, `QUESTHOLD_AI_BASE_URL`, `QUESTHOLD_AI_MODEL` | per provider | AI access |
| `QUESTHOLD_AI_IMAGE_MODEL` | empty | `openrouter`/`openai`: image model that paints profile portraits from selfies |
| `QUESTHOLD_FCM_CREDENTIALS` | empty | path to the Firebase service account JSON |
| `QUESTHOLD_STYLE_PRESET` | `fantasy-parody` | default narrative style |
| `QUESTHOLD_LANGUAGE` | installer language | language of the first admin (`en`, `de`) |
| `QUESTHOLD_TIME_ZONE` | system time zone | time zone of the first party and the server |
| `QUESTHOLD_ADMIN_USERNAME`, `QUESTHOLD_ADMIN_PASSWORD` | empty | create the first admin; without them the setup code is printed |
| `QUESTHOLD_PARTY_NAME` | `Home` | name of the admin's party |
| `QUESTHOLD_AUTO_UPDATE` | `yes` | update automatically every night (`yes`/`no`) |
| `QUESTHOLD_KEEP_DATA` | `yes` | on `--uninstall`: keep database and configuration |
| `QUESTHOLD_RELEASE_URL` | GitHub releases | where to download binaries and `SHA256SUMS` (mirrors, tests) |
| `QUESTHOLD_IMAGE` | `ghcr.io/ninso112/questhold-server:<version>` | Docker image |

Example:

```sh
sudo QUESTHOLD_DOMAIN=quest.example.org QUESTHOLD_AI_PROVIDER=anthropic \
  QUESTHOLD_AI_API_KEY=sk-ant-... QUESTHOLD_ADMIN_USERNAME=alice QUESTHOLD_ADMIN_PASSWORD='…' \
  bash installer.sh --unattended
```

## Manual installation

On other systems, run the release binary (or the Docker image) with the variables from
`server/.env.example`; the server creates and migrates its SQLite database itself. Put a reverse
proxy with HTTPS in front of it and set `QUESTHOLD_TRUST_PROXY=true`.
