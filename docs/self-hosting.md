# Self-hosting

The easiest way is the [installer](installer.md): on Debian, Ubuntu, Fedora or Arch it sets up
the server, HTTPS, the firewall and the first admin, and it updates and backs up later. This page
is for everything else: running Questhold with your own Docker Compose or service manager, behind
your own reverse proxy.

Questhold is one binary with an SQLite database. It needs about 30 MB of RAM, a domain with
HTTPS (Android refuses plain HTTP except on a local network) and, for AI stories, an API key.

## Docker Compose

```yaml
# compose.yaml
services:
  questhold:
    image: ghcr.io/ninso112/questhold-server:latest # or a version, e.g. :0.1.0
    restart: unless-stopped
    env_file: questhold.env
    environment:
      QUESTHOLD_BIND: 0.0.0.0:8080
      QUESTHOLD_DATABASE_URL: sqlite:///data/questhold.db
      QUESTHOLD_TRUST_PROXY: "true"
    volumes:
      - questhold-data:/data
    ports:
      - 127.0.0.1:8080:8080 # only the reverse proxy talks to it
volumes:
  questhold-data:
```

```sh
# questhold.env (keep it private: chmod 600)
QUESTHOLD_JWT_SECRET=<openssl rand -hex 32>
QUESTHOLD_SETUP_CODE=<openssl rand -hex 8>   # the first account needs it and becomes admin
QUESTHOLD_AI_API_KEY=<your Anthropic key>     # optional: without it quests keep their plain title
```

`docker compose up -d`, then register in the app with the setup code. All variables, including
other AI providers, the default narration style and open registration, are described in
[`server/.env.example`](../server/.env.example) and [AI stories](ai-stories.md).

Without Docker, run the release binary (`questhold-server-<x86_64|aarch64>-linux-musl` from the
[releases](https://github.com/Ninso112/Questhold/releases), checked against `SHA256SUMS`) with the
same variables from your service manager. It creates and migrates its database itself.

## Reverse proxy

Questhold expects to be reached over HTTPS at the root of a (sub)domain. With
`QUESTHOLD_TRUST_PROXY=true` it takes the client address from `X-Forwarded-For` for its rate
limits; only set it when a proxy is really in front.

Caddy (gets certificates by itself):

```caddy
quests.example.org {
    reverse_proxy 127.0.0.1:8080
}
```

nginx, with a certificate from certbot or similar:

```nginx
server {
    listen 443 ssl;
    http2 on;
    server_name quests.example.org;
    ssl_certificate     /etc/letsencrypt/live/quests.example.org/fullchain.pem;
    ssl_certificate_key /etc/letsencrypt/live/quests.example.org/privkey.pem;

    location / {
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }

    # Private calendar and board links carry their secret in the path: keep it out of the log.
    location ~ ^/(calendar|board)/ {
        access_log off;
        proxy_pass http://127.0.0.1:8080;
        proxy_set_header Host $host;
        proxy_set_header X-Forwarded-For $proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto $scheme;
    }
}
```

Caddy writes no access log unless asked to. With nginx, the second `location` keeps the private
calendar and board links (their secret is part of the path) out of the access log; add the same to
any other proxy that logs requests.

`https://quests.example.org/healthz` answers `ok` when everything works.

## Push notifications

Without further setup the app checks for news every 30 minutes. For instant notifications, set up
Firebase Cloud Messaging as described in [notifications](notifications.md): the server needs the
service account (`QUESTHOLD_FCM_CREDENTIALS`), and the app must be built with the matching
`google-services.json`; the official APKs carry the project's own.

## Backups

Everything lives in the SQLite database. Back it up while the server runs with

```sh
sqlite3 /path/to/questhold.db ".backup '/backups/questhold-$(date +%F).db'"
```

(with Docker: the volume's path from `docker volume inspect questhold-data`). To restore, stop the
server, put the copy in place of `questhold.db` and start it again.

The server admin can also turn on daily backups in the app: copies next to the database and,
optionally, on a WebDAV server. Backups are **not encrypted**: they hold the password hashes, the
photos and the WebDAV password itself. Only use a WebDAV server you trust as much as this one.

## Updates

Pull the new image (`docker compose pull && docker compose up -d`) or replace the binary, after a
backup. The server migrates its database on start; there is no way back to an older version
except restoring the backup.

The app and the server check each other: `/api/v1/meta` tells the app the API version and the
oldest app it supports (`QUESTHOLD_MIN_APP_VERSION_CODE`). An app that is too old asks the user to
update, one that is newer than the server tells them the server is out of date. The app updates
itself from GitHub releases ([updates](updates.md)).

## Forgotten passwords

Party admins issue reset codes for their members in the app. Nobody can do that for the server
admin (the account that holds the backup settings); create their code on the server, with the same
settings the server runs with:

```sh
docker compose exec questhold questhold-server reset-code <username>   # Docker Compose
docker exec questhold questhold-server reset-code <username>           # installer, Docker mode
sudo systemd-run --uid=questhold -p EnvironmentFile=/etc/questhold/questhold.env --pipe --wait \
  /opt/questhold/questhold-server reset-code <username>               # installer, binary mode
```

The code is valid for a day and is redeemed in the app under "Forgot password".
