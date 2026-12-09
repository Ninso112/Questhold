#!/usr/bin/env bash
# SPDX-FileCopyrightText: 2026 Questhold contributors
# SPDX-License-Identifier: GPL-3.0-or-later
#
# Installs, updates or removes a Questhold server on Debian/Ubuntu, Fedora or Arch Linux.
# Run `installer.sh --help` for the options; every question can be answered by an environment
# variable for unattended installs (see docs/installer.md).

set -euo pipefail

readonly REPO="Ninso112/Questhold"
readonly IMAGE_REPO="ghcr.io/ninso112/questhold-server"
readonly ETC=/etc/questhold
readonly OPT=/opt/questhold
readonly DATA=/var/lib/questhold
readonly STATE="$ETC/install.conf"
readonly ENV_FILE="$ETC/questhold.env"
readonly UNIT=/etc/systemd/system/questhold.service
readonly LOG=/var/log/questhold-install.log
readonly NGINX_SITE=/etc/nginx/conf.d/questhold.conf
readonly LIB=/usr/local/lib/questhold
readonly UPDATE_UNIT=/etc/systemd/system/questhold-update.service
readonly UPDATE_TIMER=/etc/systemd/system/questhold-update.timer

# --- Texts: English, German when the locale is German. Add a language by adding an array. -----

declare -A EN=(
  [usage]="Usage: installer.sh [--update | --auto-update | --uninstall] [--unattended] [--help]

  (no option)   install, or offer update/uninstall if Questhold is already installed
  --update      update an existing installation (backup, migrate, roll back on failure)
  --auto-update update only if a new version is out (what the daily timer runs)
  --uninstall   remove Questhold (asks whether to keep the data)
  --unattended  ask nothing; take answers from QUESTHOLD_* environment variables
  --help        show this help

Unattended variables: QUESTHOLD_INSTALL_MODE (native|docker), QUESTHOLD_VERSION (latest|nightly|vX.Y.Z),
QUESTHOLD_PORT, QUESTHOLD_DOMAIN, QUESTHOLD_LISTEN (local|lan), QUESTHOLD_FIREWALL (yes|no),
QUESTHOLD_AI_PROVIDER (anthropic|openrouter|openai|none), QUESTHOLD_AI_API_KEY, QUESTHOLD_AI_BASE_URL,
QUESTHOLD_AI_MODEL, QUESTHOLD_AI_IMAGE_MODEL, QUESTHOLD_FCM_CREDENTIALS (path), QUESTHOLD_STYLE_PRESET, QUESTHOLD_DEFAULT_LANG,
QUESTHOLD_TIME_ZONE, QUESTHOLD_ADMIN_USERNAME, QUESTHOLD_ADMIN_PASSWORD, QUESTHOLD_PARTY_NAME,
QUESTHOLD_AUTO_UPDATE (yes|no), QUESTHOLD_KEEP_DATA (yes|no). See docs/installer.md."
  [need_root]="Please run the installer as root, e.g. with sudo."
  [unsupported_os]="Unsupported system (%s). Questhold's installer supports Debian, Ubuntu, Fedora (and RHEL relatives) and Arch Linux. See docs/installer.md for a manual installation."
  [unsupported_arch]="Unsupported architecture %s: only x86_64 and aarch64 are available."
  [no_systemd]="systemd is not running here; the native installation needs it. Choose Docker, or see docs/installer.md."
  [detected]="Detected %s on %s."
  [log_at]="Log: %s"
  [existing]="Questhold is already installed here (%s)."
  [existing_choice]="Update, uninstall or quit? [u/r/q]"
  [packages]="These packages will be installed: %s"
  [continue]="Continue?"
  [aborted]="Aborted. Nothing more was changed."
  [mode]="Install as native binary with systemd (1) or with Docker Compose (2)?"
  [port_busy]="Port %s is already in use."
  [port]="Port for the Questhold server"
  [domain]="Domain for HTTPS, e.g. quest.example.org (empty: no domain, plain HTTP)"
  [dns_ok]="%s points to this server (%s)."
  [dns_wrong]="%s resolves to %s, but this server's public address is %s. Let's Encrypt can only issue a certificate once the domain points here (an A/AAAA record at your DNS provider)."
  [dns_none]="%s does not resolve yet. Let's Encrypt needs an A/AAAA record pointing to this server."
  [continue_anyway]="Continue anyway?"
  [listen]="Without a domain: reachable only on this machine (local) or in your network (lan)?"
  [http_warning]="Without a domain the server speaks plain HTTP. Use it only at home or behind your own proxy: passwords travel unencrypted."
  [proxy_existing]="%s is already running; its configuration is left alone."
  [snippet_saved]="Configuration for %s saved as %s:"
  [proxy_other]="Ports 80/443 belong to \"%s\" (another web server or proxy, perhaps in Docker); it is left alone."
  [proxy_other_hint]="Let it forward %s to 127.0.0.1:%s, like the Caddy example above; it also takes care of HTTPS."
  [nginx_place]="Install it as %s and reload nginx?"
  [nginx_cert]="For HTTPS, run afterwards: certbot --nginx -d %s"
  [caddy_import]="Add this line to your Caddyfile and reload Caddy: import %s"
  [firewall]="%s is active. Open %s?"
  [ai_provider]="AI for quest stories: anthropic, openrouter, openai (any OpenAI-compatible API, e.g. Ollama) or none"
  [ai_key]="API key (input hidden; empty for none)"
  [ai_base]="Base URL of the API"
  [ai_model]="Model"
  [ai_image_model]="Image model that paints profile pictures from selfies (empty: pictures stay photos)"
  [fcm]="Path to the Firebase service account JSON for push notifications (empty: no push, the app polls)"
  [fcm_missing]="File %s not found."
  [style]="Default narrative style (%s); parties can change it in the app"
  [language]="Default language (en, de)"
  [time_zone]="Time zone"
  [downloading]="Downloading %s ..."
  [no_release]="There is no stable release yet: installing the nightly build."
  [checksum_ok]="Checksum verified."
  [checksum_bad]="Checksum mismatch for %s. The download is not trustworthy; nothing was installed."
  [checksum_missing]="No checksum for %s in SHA256SUMS."
  [starting]="Starting Questhold ..."
  [healthy]="Questhold is up."
  [unhealthy]="Questhold did not become healthy. Logs: %s"
  [admin_now]="Create the first admin account now? (Otherwise you get a one-time setup code for the app.)"
  [admin_user]="Admin username"
  [admin_password]="Admin password (at least 10 characters, hidden)"
  [admin_repeat]="Repeat the password"
  [password_mismatch]="The passwords differ or are shorter than 10 characters."
  [party_name]="Name of your party (household)"
  [admin_done]="Admin %s and party \"%s\" created. Sign in with the app."
  [admin_failed]="Creating the admin failed; use the setup code in the app instead."
  [summary]="Questhold is installed."
  [summary_url]="Server URL for the app:   %s"
  [summary_setup]="Setup code (first account): %s"
  [summary_paths]="Config: %s   Data: %s"
  [summary_logs]="Logs:     %s"
  [summary_update]="Update:   sudo bash installer.sh --update"
  [summary_remove]="Remove:   sudo bash installer.sh --uninstall"
  [not_installed]="Questhold is not installed here."
  [backup]="Database backup: %s"
  [updated]="Updated to %s."
  [rollback]="The new version did not start; restored the previous version and database."
  [uninstall_confirm]="Remove Questhold from this server?"
  [keep_data]="Keep the database and configuration (for a later reinstall)?"
  [removed]="Questhold was removed. Installed packages (Caddy, Docker, ...) and firewall rules stay."
  [kept]="Kept: %s and %s"
  [file_exists]="%s exists already. Overwrite it?"
  [auto_update]="Update Questhold automatically every night (with backup and rollback)?"
  [auto_update_on]="Automatic updates are on (daily around 04:00, log: %s)."
  [auto_update_off]="Automatic updates are off."
  [up_to_date]="Questhold %s is up to date."
)

declare -A DE=(
  [usage]="Aufruf: installer.sh [--update | --auto-update | --uninstall] [--unattended] [--help]

  (ohne Option) installieren, oder bei bestehender Installation Update/Deinstallation anbieten
  --update      bestehende Installation aktualisieren (Backup, Migration, Rollback bei Fehler)
  --auto-update nur aktualisieren, wenn es eine neue Version gibt (läuft täglich per Timer)
  --uninstall   Questhold entfernen (fragt, ob die Daten bleiben sollen)
  --unattended  nichts fragen; Antworten aus QUESTHOLD_*-Umgebungsvariablen
  --help        diese Hilfe

Variablen siehe englische Hilfe (LANG=C) und docs/installer.md."
  [need_root]="Bitte den Installer als root ausführen, z. B. mit sudo."
  [unsupported_os]="Nicht unterstütztes System (%s). Der Installer unterstützt Debian, Ubuntu, Fedora (und RHEL-Verwandte) und Arch Linux. Eine manuelle Installation beschreibt docs/installer.md."
  [unsupported_arch]="Nicht unterstützte Architektur %s: es gibt nur x86_64 und aarch64."
  [no_systemd]="Hier läuft kein systemd; die native Installation braucht es. Wähle Docker oder siehe docs/installer.md."
  [detected]="Erkannt: %s auf %s."
  [log_at]="Protokoll: %s"
  [existing]="Questhold ist hier bereits installiert (%s)."
  [existing_choice]="Aktualisieren, deinstallieren oder beenden? [u/r/q]"
  [packages]="Folgende Pakete werden installiert: %s"
  [continue]="Fortfahren?"
  [aborted]="Abgebrochen. Sonst wurde nichts verändert."
  [mode]="Als natives Programm mit systemd (1) oder mit Docker Compose (2) installieren?"
  [port_busy]="Port %s ist bereits belegt."
  [port]="Port für den Questhold-Server"
  [domain]="Domain für HTTPS, z. B. quest.example.org (leer: keine Domain, nur HTTP)"
  [dns_ok]="%s zeigt auf diesen Server (%s)."
  [dns_wrong]="%s zeigt auf %s, die öffentliche Adresse dieses Servers ist aber %s. Let's Encrypt stellt erst ein Zertifikat aus, wenn die Domain hierher zeigt (A/AAAA-Eintrag beim DNS-Anbieter)."
  [dns_none]="%s lässt sich noch nicht auflösen. Let's Encrypt braucht einen A/AAAA-Eintrag, der auf diesen Server zeigt."
  [continue_anyway]="Trotzdem fortfahren?"
  [listen]="Ohne Domain: nur auf diesem Rechner (local) oder im ganzen Netzwerk (lan) erreichbar?"
  [http_warning]="Ohne Domain spricht der Server unverschlüsseltes HTTP. Nur zu Hause oder hinter einem eigenen Proxy nutzen: Passwörter gehen unverschlüsselt übers Netz."
  [proxy_existing]="%s läuft bereits; seine Konfiguration bleibt unangetastet."
  [snippet_saved]="Konfiguration für %s gespeichert als %s:"
  [proxy_other]="Die Ports 80/443 gehören \"%s\" (einem anderen Webserver oder Proxy, vielleicht in Docker); er bleibt unangetastet."
  [proxy_other_hint]="Lass ihn %s an 127.0.0.1:%s weiterleiten, wie im Caddy-Beispiel oben; er kümmert sich dann auch um HTTPS."
  [nginx_place]="Als %s einrichten und nginx neu laden?"
  [nginx_cert]="Für HTTPS danach ausführen: certbot --nginx -d %s"
  [caddy_import]="Diese Zeile in dein Caddyfile einfügen und Caddy neu laden: import %s"
  [firewall]="%s ist aktiv. %s freigeben?"
  [ai_provider]="KI für Quest-Storys: anthropic, openrouter, openai (jede OpenAI-kompatible API, z. B. Ollama) oder none"
  [ai_key]="API-Schlüssel (verdeckte Eingabe; leer für keinen)"
  [ai_base]="Basis-URL der API"
  [ai_model]="Modell"
  [ai_image_model]="Bildmodell, das aus Selfies Profilbilder malt (leer: Bilder bleiben Fotos)"
  [fcm]="Pfad zur Firebase-Service-Account-JSON für Push (leer: kein Push, die App fragt selbst nach)"
  [fcm_missing]="Datei %s nicht gefunden."
  [style]="Standard-Erzählstil (%s); jede Party kann ihn in der App ändern"
  [language]="Standardsprache (en, de)"
  [time_zone]="Zeitzone"
  [downloading]="Lade %s herunter ..."
  [no_release]="Es gibt noch kein stabiles Release: installiere den Nightly-Build."
  [checksum_ok]="Prüfsumme stimmt."
  [checksum_bad]="Prüfsumme von %s stimmt nicht. Der Download ist nicht vertrauenswürdig; es wurde nichts installiert."
  [checksum_missing]="Keine Prüfsumme für %s in SHA256SUMS."
  [starting]="Starte Questhold ..."
  [healthy]="Questhold läuft."
  [unhealthy]="Questhold ist nicht hochgekommen. Logs: %s"
  [admin_now]="Jetzt das erste Admin-Konto anlegen? (Sonst bekommst du einen einmaligen Setup-Code für die App.)"
  [admin_user]="Benutzername des Admins"
  [admin_password]="Admin-Passwort (mindestens 10 Zeichen, verdeckt)"
  [admin_repeat]="Passwort wiederholen"
  [password_mismatch]="Die Passwörter unterscheiden sich oder sind kürzer als 10 Zeichen."
  [party_name]="Name deiner Party (Haushalt)"
  [admin_done]="Admin %s und Party \"%s\" angelegt. Melde dich in der App an."
  [admin_failed]="Admin konnte nicht angelegt werden; nutze stattdessen den Setup-Code in der App."
  [summary]="Questhold ist installiert."
  [summary_url]="Server-URL für die App:   %s"
  [summary_setup]="Setup-Code (erstes Konto): %s"
  [summary_paths]="Konfiguration: %s   Daten: %s"
  [summary_logs]="Logs:          %s"
  [summary_update]="Update:        sudo bash installer.sh --update"
  [summary_remove]="Entfernen:     sudo bash installer.sh --uninstall"
  [not_installed]="Questhold ist hier nicht installiert."
  [backup]="Datenbank-Backup: %s"
  [updated]="Aktualisiert auf %s."
  [rollback]="Die neue Version startete nicht; vorherige Version und Datenbank wurden wiederhergestellt."
  [uninstall_confirm]="Questhold von diesem Server entfernen?"
  [keep_data]="Datenbank und Konfiguration behalten (für eine spätere Neuinstallation)?"
  [removed]="Questhold wurde entfernt. Installierte Pakete (Caddy, Docker, ...) und Firewall-Regeln bleiben."
  [kept]="Behalten: %s und %s"
  [file_exists]="%s existiert bereits. Überschreiben?"
  [auto_update]="Questhold jede Nacht automatisch aktualisieren (mit Backup und Rollback)?"
  [auto_update_on]="Automatische Updates sind an (täglich gegen 04:00, Log: %s)."
  [auto_update_off]="Automatische Updates sind aus."
  [up_to_date]="Questhold %s ist aktuell."
)

LANG_CODE=en
case "${LC_ALL:-${LC_MESSAGES:-${LANG:-}}}" in de*) LANG_CODE=de ;; esac

# Prints a text in the user's language; arguments fill the %s.
t() {
  local key=$1 format
  shift
  if [[ $LANG_CODE == de && -n ${DE[$key]:-} ]]; then format=${DE[$key]}; else format=${EN[$key]}; fi
  # shellcheck disable=SC2059 # the format comes from the tables above
  printf "$format" "$@"
}

# --- Output and questions --------------------------------------------------------------------

if [[ -t 1 && -z ${NO_COLOR:-} ]]; then
  BOLD=$'\e[1m' RED=$'\e[31m' GREEN=$'\e[32m' YELLOW=$'\e[33m' RESET=$'\e[0m'
else
  BOLD='' RED='' GREEN='' YELLOW='' RESET=''
fi

info() { printf '%s==>%s %s\n' "$BOLD" "$RESET" "$(t "$@")"; }
ok() { printf '%s ok%s %s\n' "$GREEN" "$RESET" "$(t "$@")"; }
warn() { printf '%s !!%s %s\n' "$YELLOW" "$RESET" "$(t "$@")" >&2; }
die() {
  printf '%sxx%s %s\n' "$RED" "$RESET" "$(t "$@")" >&2
  exit 1
}

UNATTENDED=false

# ask VAR key default: sets VAR from the environment (unattended) or the terminal.
# ask VAR key default [args]: args fill the question's placeholders.
ask() {
  local var=$1 key=$2 default=${!1:-$3} answer
  if $UNATTENDED; then
    printf -v "$var" '%s' "$default"
    return
  fi
  read -r -p "$(t "$key" "${@:4}") [${default}]: " answer </dev/tty
  printf -v "$var" '%s' "${answer:-$default}"
}

# ask_secret VAR key: like ask, without echo and without a shown default.
ask_secret() {
  local var=$1 key=$2 answer
  if $UNATTENDED; then
    printf -v "$var" '%s' "${!1:-}"
    return
  fi
  read -r -s -p "$(t "$key"): " answer </dev/tty
  echo >&2
  printf -v "$var" '%s' "${answer:-${!1:-}}"
}

# confirm key default(y|n) [args]: unattended takes the default.
confirm() {
  local key=$1 default=$2 answer hint="[y/N]"
  shift 2
  [[ $default == y ]] && hint="[Y/n]"
  if $UNATTENDED; then
    [[ $default == y ]]
    return
  fi
  read -r -p "$(t "$key" "$@") $hint " answer </dev/tty
  answer=${answer:-$default}
  [[ ${answer,,} == y* || ${answer,,} == j* ]]
}

# --- System detection ------------------------------------------------------------------------

FAMILY='' ARCH=''

detect_system() {
  [[ $(id -u) -eq 0 ]] || die need_root
  # shellcheck disable=SC1091 # provided by the system
  . /etc/os-release
  case " ${ID:-} ${ID_LIKE:-} " in
    *" debian "* | *" ubuntu "*) FAMILY=debian ;;
    *" fedora "* | *" rhel "* | *" centos "*) FAMILY=fedora ;;
    *" arch "*) FAMILY=arch ;;
    *) die unsupported_os "${PRETTY_NAME:-unknown}" ;;
  esac
  ARCH=$(uname -m)
  [[ $ARCH == x86_64 || $ARCH == aarch64 ]] || die unsupported_arch "$ARCH"
  info detected "${PRETTY_NAME:-$ID}" "$ARCH"
}

has_systemd() { [[ -d /run/systemd/system ]]; }

# Package names per family for the commands the installer uses.
package_for() {
  case "$FAMILY:$1" in
    *:curl) echo curl ca-certificates ;;
    debian:sqlite3) echo sqlite3 ;;
    *:sqlite3) echo sqlite ;;
    fedora:ss) echo iproute ;;
    *:ss) echo iproute2 ;;
    *:openssl) echo openssl ;;
    debian:useradd) echo passwd ;;
    fedora:useradd) echo shadow-utils ;;
    arch:useradd) echo shadow ;;
    *:caddy) echo caddy ;;
    debian:docker) echo docker.io ;;
    fedora:docker) echo moby-engine ;;
    arch:docker) echo docker ;;
  esac
}

install_packages() {
  case $FAMILY in
    debian) DEBIAN_FRONTEND=noninteractive apt-get update -qq && DEBIAN_FRONTEND=noninteractive apt-get install -y -qq "$@" ;;
    fedora) dnf install -y -q "$@" ;;
    arch) pacman -Sy --needed --noconfirm "$@" ;;
  esac
}

# ensure_commands cmd...: installs what is missing, after asking.
ensure_commands() {
  local cmd packages=()
  for cmd in "$@"; do
    command -v "$cmd" >/dev/null 2>&1 && continue
    # shellcheck disable=SC2207 # package names contain no spaces
    packages+=($(package_for "$cmd"))
  done
  if [[ $* == *docker* ]] && ! docker compose version >/dev/null 2>&1 && ! command -v docker-compose >/dev/null 2>&1; then
    case $FAMILY in
      debian) packages+=("$(apt-cache show docker-compose-v2 >/dev/null 2>&1 && echo docker-compose-v2 || echo docker-compose)") ;;
      *) packages+=(docker-compose) ;;
    esac
  fi
  [[ ${#packages[@]} -eq 0 ]] && return 0
  info packages "${packages[*]}"
  confirm continue y || die aborted
  install_packages "${packages[@]}"
}

port_free() { [[ -z $(ss -Htln "sport = :$1") ]]; }

compose() {
  if docker compose version >/dev/null 2>&1; then
    docker compose -p questhold -f "$ETC/compose.yaml" "$@"
  else
    docker-compose -p questhold -f "$ETC/compose.yaml" "$@"
  fi
}

# Escapes a string for a JSON value.
json_string() {
  local s=$1
  s=${s//\\/\\\\}
  s=${s//\"/\\\"}
  printf '"%s"' "$s"
}

wait_healthy() {
  info starting
  for _ in $(seq 60); do
    if curl -fsS -o /dev/null "http://127.0.0.1:$PORT/healthz" 2>/dev/null; then
      ok healthy
      return 0
    fi
    sleep 1
  done
  return 1
}

logs_command() {
  if [[ $MODE == docker ]]; then echo "docker logs questhold"; else echo "journalctl -u questhold"; fi
}

# --- Download --------------------------------------------------------------------------------

release_url() {
  if [[ -n ${QUESTHOLD_RELEASE_URL:-} ]]; then
    echo "${QUESTHOLD_RELEASE_URL%/}"
  elif [[ $VERSION == latest ]]; then
    echo "https://github.com/$REPO/releases/latest/download"
  else
    echo "https://github.com/$REPO/releases/download/$VERSION"
  fi
}

binary_asset() { echo "questhold-server-$ARCH-linux-musl"; }

# expected_sum asset: the release's checksum of a file.
expected_sum() {
  curl -fsSL "$(release_url)/SHA256SUMS" | awk -v f="$1" '$2 == f || $2 == "*" f { print $1 }'
}

# download_asset asset target: fetches a release file and checks it against SHA256SUMS.
download_asset() {
  local asset=$1 target=$2 base tmp expected actual
  base=$(release_url)
  tmp=$(mktemp -d)
  info downloading "$base/$asset"
  curl -fsSL --proto '=https,http' -o "$tmp/$asset" "$base/$asset"
  expected=$(expected_sum "$asset")
  [[ -n $expected ]] || die checksum_missing "$asset"
  actual=$(sha256sum "$tmp/$asset" | awk '{ print $1 }')
  [[ $expected == "$actual" ]] || {
    rm -rf "$tmp"
    die checksum_bad "$asset"
  }
  ok checksum_ok
  # A rename, not an overwrite: the timer's bash may be reading the installer copy right now.
  install -m 755 "$tmp/$asset" "$target.tmp"
  mv -f "$target.tmp" "$target"
  rm -rf "$tmp"
}

download_binary() { download_asset "$(binary_asset)" "$1"; }

# Before the first release `latest` does not exist: take the nightly build instead of failing later.
resolve_version() {
  [[ $VERSION == latest && -z ${QUESTHOLD_RELEASE_URL:-} ]] || return 0
  curl -fsIL -o /dev/null "https://github.com/$REPO/releases/latest/download/SHA256SUMS" && return 0
  warn no_release
  VERSION=nightly
}

image_tag() { echo "${QUESTHOLD_IMAGE:-$IMAGE_REPO:$VERSION}"; }

# --- Questions -------------------------------------------------------------------------------

choose_mode() {
  local choice
  QUESTHOLD_INSTALL_MODE=${QUESTHOLD_INSTALL_MODE:-native}
  if $UNATTENDED; then
    MODE=$QUESTHOLD_INSTALL_MODE
  else
    choice=1
    [[ $QUESTHOLD_INSTALL_MODE == docker ]] && choice=2
    ask choice mode "$choice"
    MODE=native
    [[ $choice == 2 ]] && MODE=docker
  fi
  [[ $MODE == docker ]] || has_systemd || die no_systemd
}

choose_port() {
  local suggestion=${QUESTHOLD_PORT:-8080}
  # A port given explicitly is checked as it is; otherwise suggest the first free one.
  if [[ -z ${QUESTHOLD_PORT:-} ]]; then
    while ! port_free "$suggestion"; do suggestion=$((suggestion + 1)); done
  fi
  while true; do
    PORT=$suggestion
    ask PORT port "$suggestion"
    [[ $PORT =~ ^[0-9]+$ ]] && ((PORT > 0 && PORT < 65536)) && port_free "$PORT" && return
    warn port_busy "$PORT"
    $UNATTENDED && exit 1
  done
}

check_dns() {
  local resolved public
  resolved=$(getent ahosts "$DOMAIN" | awk '{ print $1 }' | sort -u | tr '\n' ' ')
  # The public address as the internet sees it (an outside service, nothing else is sent).
  public=$(curl -fsS --max-time 5 https://api.ipify.org 2>/dev/null || true)
  if [[ -z $resolved ]]; then
    warn dns_none "$DOMAIN"
  elif [[ -z $public || " $resolved" == *" $public "* ]]; then
    ok dns_ok "$DOMAIN" "${resolved% }"
    return
  else
    warn dns_wrong "$DOMAIN" "${resolved% }" "$public"
  fi
  confirm continue_anyway y || die aborted
}

choose_address() {
  DOMAIN=${QUESTHOLD_DOMAIN:-}
  ask DOMAIN domain ""
  LISTEN=local
  if [[ -n $DOMAIN ]]; then
    check_dns
    return
  fi
  LISTEN=${QUESTHOLD_LISTEN:-lan}
  ask LISTEN listen "$LISTEN"
  [[ $LISTEN == local ]] || LISTEN=lan
  warn http_warning
}

choose_config() {
  local styles
  AI_PROVIDER=${QUESTHOLD_AI_PROVIDER:-none}
  ask AI_PROVIDER ai_provider "$AI_PROVIDER"
  AI_KEY='' AI_BASE='' AI_MODEL='' AI_IMAGE_MODEL=''
  case $AI_PROVIDER in
    anthropic)
      AI_BASE=${QUESTHOLD_AI_BASE_URL:-https://api.anthropic.com}
      AI_MODEL=${QUESTHOLD_AI_MODEL:-claude-haiku-5-5}
      ;;
    openrouter)
      AI_BASE=${QUESTHOLD_AI_BASE_URL:-https://openrouter.ai/api/v1}
      AI_MODEL=${QUESTHOLD_AI_MODEL:-anthropic/claude-haiku-5.5}
      ;;
    openai)
      AI_BASE=${QUESTHOLD_AI_BASE_URL:-http://127.0.0.1:11434/v1}
      AI_MODEL=${QUESTHOLD_AI_MODEL:-llama3.3}
      ;;
    *) AI_PROVIDER=none ;;
  esac
  if [[ $AI_PROVIDER != none ]]; then
    AI_KEY=${QUESTHOLD_AI_API_KEY:-}
    ask_secret AI_KEY ai_key
    ask AI_BASE ai_base "$AI_BASE"
    ask AI_MODEL ai_model "$AI_MODEL"
    # Portraits use the OpenAI-style images API (OpenRouter and compatible servers).
    if [[ $AI_PROVIDER != anthropic ]]; then
      AI_IMAGE_MODEL=${QUESTHOLD_AI_IMAGE_MODEL:-}
      ask AI_IMAGE_MODEL ai_image_model "$AI_IMAGE_MODEL"
    fi
  fi

  FCM=${QUESTHOLD_FCM_CREDENTIALS:-}
  while true; do
    ask FCM fcm ""
    [[ -z $FCM || -f $FCM ]] && break
    warn fcm_missing "$FCM"
    $UNATTENDED && exit 1
    FCM=''
  done

  styles="cozy, fantasy-parody, heroic-epic, pirates, sci-fi, silly"
  STYLE=${QUESTHOLD_STYLE_PRESET:-fantasy-parody}
  ask STYLE style "$STYLE" "$styles"
  [[ ", $styles, " == *", $STYLE, "* ]] || STYLE=fantasy-parody

  DEFAULT_LANG=${QUESTHOLD_DEFAULT_LANG:-$LANG_CODE}
  ask DEFAULT_LANG language "$DEFAULT_LANG"
  [[ $DEFAULT_LANG == de ]] || DEFAULT_LANG=en
  TIME_ZONE=${QUESTHOLD_TIME_ZONE:-$(timedatectl show -p Timezone --value 2>/dev/null || readlink /etc/localtime | sed 's|.*/zoneinfo/||' || echo UTC)}
  ask TIME_ZONE time_zone "${TIME_ZONE:-UTC}"
}

# --- Writing the installation ----------------------------------------------------------------

write_env() {
  local bind database fcm_path trust=false
  if [[ $MODE == docker ]]; then
    bind=0.0.0.0:8080 database=sqlite:///data/questhold.db fcm_path=/run/secrets/firebase.json
  else
    bind=127.0.0.1:$PORT database=sqlite://$DATA/questhold.db fcm_path=$ETC/firebase.json
    [[ $LISTEN == lan ]] && bind=0.0.0.0:$PORT
  fi
  [[ -n $DOMAIN ]] && trust=true
  SETUP_CODE=$(openssl rand -hex 8 | tr 'a-f' 'A-F')
  umask 077
  {
    echo "# Questhold server configuration, written by installer.sh. See server/.env.example."
    echo "QUESTHOLD_BIND=$bind"
    echo "QUESTHOLD_DATABASE_URL=$database"
    echo "QUESTHOLD_JWT_SECRET=$(openssl rand -base64 48 | tr -d '\n')"
    echo "QUESTHOLD_SETUP_CODE=$SETUP_CODE"
    echo "QUESTHOLD_TRUST_PROXY=$trust"
    if [[ $AI_PROVIDER == none ]]; then
      echo "QUESTHOLD_AI_PROVIDER=none"
    else
      echo "QUESTHOLD_AI_PROVIDER=$([[ $AI_PROVIDER == anthropic ]] && echo anthropic || echo openai)"
      echo "QUESTHOLD_AI_API_KEY=$AI_KEY"
      echo "QUESTHOLD_AI_BASE_URL=$AI_BASE"
      echo "QUESTHOLD_AI_MODEL=$AI_MODEL"
      [[ -n $AI_IMAGE_MODEL ]] && echo "QUESTHOLD_AI_IMAGE_MODEL=$AI_IMAGE_MODEL"
    fi
    [[ -n $FCM ]] && echo "QUESTHOLD_FCM_CREDENTIALS=$fcm_path"
    echo "QUESTHOLD_STYLE_PRESET=$STYLE"
    echo "TZ=$TIME_ZONE"
    echo "RUST_LOG=info"
  } >"$ENV_FILE"
  chmod 600 "$ENV_FILE"
  umask 022
}

write_state() {
  {
    echo "MODE=$MODE"
    echo "VERSION=$VERSION"
    echo "PORT=$PORT"
    echo "DOMAIN=$DOMAIN"
    echo "LISTEN=$LISTEN"
    echo "PROXY=$PROXY"
    echo "AUTO_UPDATE=$AUTO_UPDATE"
  } >"$STATE"
  chmod 600 "$STATE"
}

install_native() {
  ensure_commands curl sqlite3 ss openssl useradd
  if ! id questhold >/dev/null 2>&1; then
    useradd --system --user-group --home-dir "$DATA" --no-create-home \
      --shell "$(command -v nologin || echo /usr/sbin/nologin)" questhold
  fi
  install -d -m 755 "$OPT"
  install -d -m 750 -o questhold -g questhold "$DATA"
  install -d -m 755 "$ETC"
  download_binary "$OPT/questhold-server"
  write_env
  if [[ -n $FCM ]]; then
    install -m 640 -o root -g questhold "$FCM" "$ETC/firebase.json"
  fi
  cat >"$UNIT" <<EOF
[Unit]
Description=Questhold server
Documentation=https://github.com/$REPO
After=network-online.target
Wants=network-online.target

[Service]
User=questhold
Group=questhold
EnvironmentFile=$ENV_FILE
ExecStart=$OPT/questhold-server
Restart=on-failure
RestartSec=5
UMask=0077
ReadWritePaths=$DATA
NoNewPrivileges=yes
ProtectSystem=strict
ProtectHome=yes
PrivateTmp=yes
PrivateDevices=yes
ProtectKernelTunables=yes
ProtectKernelModules=yes
ProtectKernelLogs=yes
ProtectControlGroups=yes
ProtectClock=yes
ProtectHostname=yes
RestrictSUIDSGID=yes
RestrictRealtime=yes
RestrictNamespaces=yes
LockPersonality=yes
MemoryDenyWriteExecute=yes
SystemCallArchitectures=native
SystemCallFilter=@system-service
SystemCallFilter=~@privileged
CapabilityBoundingSet=
RestrictAddressFamilies=AF_INET AF_INET6 AF_UNIX

[Install]
WantedBy=multi-user.target
EOF
  systemctl daemon-reload
  systemctl enable --now questhold
}

install_docker() {
  local ports="127.0.0.1:$PORT:8080"
  ensure_commands curl sqlite3 ss openssl docker
  has_systemd && systemctl enable --now docker
  [[ $LISTEN == lan ]] && ports="$PORT:8080"
  install -d -m 755 "$ETC"
  # The image runs as the distroless "nonroot" user (uid 65532).
  install -d -m 750 -o 65532 -g 65532 "$DATA"
  write_env
  local secret=''
  if [[ -n $FCM ]]; then
    install -m 600 -o 65532 -g 65532 "$FCM" "$ETC/firebase.json"
    secret="      - $ETC/firebase.json:/run/secrets/firebase.json:ro,z"
  fi
  cat >"$ETC/compose.yaml" <<EOF
# Written by installer.sh. The image tag comes from QUESTHOLD_IMAGE in $ETC/.env.
services:
  questhold:
    image: \${QUESTHOLD_IMAGE}
    container_name: questhold
    pull_policy: missing
    restart: unless-stopped
    env_file: questhold.env
    ports:
      - "$ports"
    volumes:
      - $DATA:/data:Z
$secret
EOF
  echo "QUESTHOLD_IMAGE=$(image_tag)" >"$ETC/.env"
  compose pull --quiet || true
  compose up -d
}

# --- Reverse proxy and firewall --------------------------------------------------------------

PROXY=none

running() { has_systemd && systemctl is-active --quiet "$1" 2>/dev/null; }

# The process that listens on port 80 or 443, if any (not necessarily a systemd service: Docker).
web_port_holder() {
  ss -ltnpH '( sport = :80 or sport = :443 )' 2>/dev/null | grep -o 'users:(("[^"]*"' | head -n 1 | cut -d '"' -f 2
}

setup_proxy() {
  [[ -z $DOMAIN ]] && return 0
  local snippet holder
  holder=$(web_port_holder)
  if [[ $holder == nginx ]] && running nginx; then
    warn proxy_existing nginx
    PROXY=nginx-snippet
    snippet="$ETC/nginx.conf"
    cat >"$snippet" <<EOF
server {
    listen 80;
    listen [::]:80;
    server_name $DOMAIN;

    location / {
        proxy_pass http://127.0.0.1:$PORT;
        proxy_set_header Host \$host;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
    }

    # Private calendar and board links carry their secret in the path: keep it out of the log.
    location ~ ^/(calendar|board)/ {
        access_log off;
        proxy_pass http://127.0.0.1:$PORT;
        proxy_set_header Host \$host;
        proxy_set_header X-Forwarded-For \$proxy_add_x_forwarded_for;
        proxy_set_header X-Forwarded-Proto \$scheme;
    }
}
EOF
    info snippet_saved nginx "$snippet"
    cat "$snippet"
    if [[ -d ${NGINX_SITE%/*} && ! -e $NGINX_SITE ]] && confirm nginx_place n "$NGINX_SITE"; then
      cp "$snippet" "$NGINX_SITE"
      if nginx -t; then systemctl reload nginx; fi
      PROXY=nginx
    fi
    info nginx_cert "$DOMAIN"
  elif [[ $holder == caddy ]] && running caddy; then
    warn proxy_existing Caddy
    PROXY=caddy-snippet
    snippet="$ETC/Caddyfile"
    printf '%s {\n\treverse_proxy 127.0.0.1:%s\n}\n' "$DOMAIN" "$PORT" >"$snippet"
    info snippet_saved Caddy "$snippet"
    cat "$snippet"
    info caddy_import "$snippet"
  elif [[ -n $holder ]]; then
    warn proxy_other "$holder"
    PROXY=other-snippet
    snippet="$ETC/Caddyfile"
    printf '%s {\n\treverse_proxy 127.0.0.1:%s\n}\n' "$DOMAIN" "$PORT" >"$snippet"
    info snippet_saved Caddy "$snippet"
    cat "$snippet"
    info proxy_other_hint "$DOMAIN" "$PORT"
  else
    ensure_commands caddy
    # Caddy was not in use: its packaged welcome page is replaced, the original kept.
    [[ -f /etc/caddy/Caddyfile ]] && cp -n /etc/caddy/Caddyfile /etc/caddy/Caddyfile.before-questhold
    printf '%s {\n\treverse_proxy 127.0.0.1:%s\n}\n' "$DOMAIN" "$PORT" >/etc/caddy/Caddyfile
    systemctl enable caddy
    systemctl restart caddy
    PROXY=caddy
  fi
}

setup_firewall() {
  local ports
  if [[ -n $DOMAIN ]]; then ports="80/tcp 443/tcp"; elif [[ $LISTEN == lan ]]; then ports="$PORT/tcp"; else return 0; fi
  local want=${QUESTHOLD_FIREWALL:-yes} p
  if command -v ufw >/dev/null && ufw status 2>/dev/null | grep -q "Status: active"; then
    if [[ $want == yes ]] && confirm firewall y ufw "$ports"; then
      for p in $ports; do ufw allow "$p"; done
    fi
  elif command -v firewall-cmd >/dev/null && firewall-cmd --state >/dev/null 2>&1; then
    if [[ $want == yes ]] && confirm firewall y firewalld "$ports"; then
      for p in $ports; do firewall-cmd --permanent --add-port="$p"; done
      firewall-cmd --reload
    fi
  fi
}

# --- First account ---------------------------------------------------------------------------

ADMIN_CREATED=false

create_admin() {
  local user password repeat party response token
  user=${QUESTHOLD_ADMIN_USERNAME:-}
  password=${QUESTHOLD_ADMIN_PASSWORD:-}
  if $UNATTENDED; then
    [[ -n $user && -n $password ]] || return 0
  else
    confirm admin_now y || return 0
    ask user admin_user "${user:-admin}"
    while true; do
      ask_secret password admin_password
      ask_secret repeat admin_repeat
      [[ $password == "$repeat" && ${#password} -ge 10 ]] && break
      warn password_mismatch
      password='' repeat=''
    done
  fi
  party=${QUESTHOLD_PARTY_NAME:-Home}
  ask party party_name "$party"

  local api="http://127.0.0.1:$PORT/api/v1"
  response=$(curl -fsS -X POST "$api/auth/register" -H 'content-type: application/json' \
    -H "accept-language: $DEFAULT_LANG" \
    --data-binary @- <<<"{\"username\":$(json_string "$user"),\"password\":$(json_string "$password"),\"display_name\":$(json_string "$user"),\"locale\":\"$DEFAULT_LANG\",\"setup_code\":\"$SETUP_CODE\"}") || {
    warn admin_failed
    return 0
  }
  token=$(sed -n 's/.*"access_token":"\([^"]*\)".*/\1/p' <<<"$response")
  if curl -fsS -o /dev/null -X POST "$api/party" -H 'content-type: application/json' \
    -H "authorization: Bearer $token" \
    --data-binary @- <<<"{\"name\":$(json_string "$party"),\"time_zone\":$(json_string "$TIME_ZONE")}"; then
    ok admin_done "$user" "$party"
    ADMIN_CREATED=true
  else
    warn admin_failed
  fi
}

summary() {
  local url
  if [[ -n $DOMAIN ]]; then
    url="https://$DOMAIN"
  elif [[ $LISTEN == lan ]]; then
    url="http://$(hostname -I 2>/dev/null | awk '{ print $1 }' || echo localhost):$PORT"
  else
    url="http://localhost:$PORT"
  fi
  echo
  printf '%s%s%s\n' "$BOLD" "$(t summary)" "$RESET"
  t summary_url "$url" && echo
  $ADMIN_CREATED || { t summary_setup "$SETUP_CODE" && echo; }
  t summary_paths "$ENV_FILE" "$DATA" && echo
  t summary_logs "$(logs_command)" && echo
  t summary_update && echo
  t summary_remove && echo
}

do_install() {
  VERSION=${QUESTHOLD_VERSION:-latest}
  ensure_commands curl
  resolve_version
  choose_mode
  ensure_commands ss
  choose_port
  choose_address
  choose_config
  if [[ $MODE == docker ]]; then install_docker; else install_native; fi
  wait_healthy || die unhealthy "$(logs_command)"
  setup_proxy
  setup_firewall
  choose_auto_update
  setup_auto_update
  write_state
  create_admin
  summary
}

# --- Automatic updates (ADR 0015) ------------------------------------------------------------

choose_auto_update() {
  if [[ -n ${QUESTHOLD_AUTO_UPDATE:-} ]]; then
    AUTO_UPDATE=$QUESTHOLD_AUTO_UPDATE
  elif confirm auto_update y; then
    AUTO_UPDATE=yes
  else
    AUTO_UPDATE=no
  fi
}

# A daily timer runs a copy of this installer (from the release being installed) with
# --auto-update; it is removed when automatic updates are off.
setup_auto_update() {
  if [[ $AUTO_UPDATE != yes ]] || ! has_systemd; then
    remove_auto_update
    ok auto_update_off
    return 0
  fi
  install -d -m 755 "$LIB"
  download_asset installer.sh "$LIB/installer.sh"
  cat >"$UPDATE_UNIT" <<EOF
[Unit]
Description=Questhold automatic update
Documentation=https://github.com/$REPO
After=network-online.target
Wants=network-online.target

[Service]
Type=oneshot
ExecStart=/usr/bin/env bash $LIB/installer.sh --auto-update
EOF
  cat >"$UPDATE_TIMER" <<'EOF'
[Unit]
Description=Daily Questhold update check

[Timer]
OnCalendar=*-*-* 04:00
RandomizedDelaySec=1h
Persistent=true

[Install]
WantedBy=timers.target
EOF
  systemctl daemon-reload
  systemctl enable --now questhold-update.timer >/dev/null
  ok auto_update_on "$LOG"
}

remove_auto_update() {
  has_systemd || return 0
  [[ -f $UPDATE_TIMER ]] || return 0
  systemctl disable --now questhold-update.timer >/dev/null 2>&1 || true
  rm -f "$UPDATE_TIMER" "$UPDATE_UNIT"
  rm -rf "$LIB"
  systemctl daemon-reload
}

# True if the release has something other than what runs here.
update_available() {
  if [[ $MODE == docker ]]; then
    local running
    running=$(docker inspect --format '{{.Image}}' questhold 2>/dev/null || true)
    docker pull --quiet "$(image_tag)" >/dev/null
    [[ $running != "$(docker image inspect --format '{{.Id}}' "$(image_tag)")" ]]
  else
    local expected
    expected=$(expected_sum "$(binary_asset)")
    [[ -n $expected ]] || die checksum_missing "$(binary_asset)"
    [[ $expected != "$(sha256sum "$OPT/questhold-server" | awk '{ print $1 }')" ]]
  fi
}

do_auto_update() {
  # shellcheck disable=SC1090 # written by this installer
  . "$STATE"
  [[ ${AUTO_UPDATE:-no} == yes ]] || exit 0
  ensure_commands curl
  if update_available; then
    do_update
  else
    ok up_to_date "$VERSION"
  fi
}

# --- Update and removal ----------------------------------------------------------------------

backup_db() {
  local db=$DATA/questhold.db
  BACKUP=''
  [[ -f $db ]] || return 0
  install -d -m 700 "$DATA/backups"
  BACKUP="$DATA/backups/questhold-$(date +%Y%m%d-%H%M%S).db"
  sqlite3 "$db" ".backup '$BACKUP'"
  info backup "$BACKUP"
  # Keep the five newest backups (names hold no spaces).
  # shellcheck disable=SC2012
  ls -1t "$DATA"/backups/questhold-*.db | tail -n +6 | xargs -r rm -f
}

restore_db() {
  [[ -n $BACKUP ]] || return 0
  rm -f "$DATA/questhold.db-wal" "$DATA/questhold.db-shm"
  cp "$BACKUP" "$DATA/questhold.db"
  if [[ $MODE == docker ]]; then chown 65532:65532 "$DATA/questhold.db"; else chown questhold:questhold "$DATA/questhold.db"; fi
}

do_update() {
  # shellcheck disable=SC1090 # written by this installer
  . "$STATE"
  VERSION=${QUESTHOLD_VERSION:-$VERSION}
  # Installations from before automatic updates are asked once.
  [[ -n ${AUTO_UPDATE:-} ]] || choose_auto_update
  [[ -z ${QUESTHOLD_AUTO_UPDATE:-} ]] || AUTO_UPDATE=$QUESTHOLD_AUTO_UPDATE
  ensure_commands curl sqlite3
  if [[ $MODE == docker ]]; then
    local previous
    previous=$(docker inspect --format '{{.Image}}' questhold 2>/dev/null || true)
    compose stop
    backup_db
    echo "QUESTHOLD_IMAGE=$(image_tag)" >"$ETC/.env"
    compose pull --quiet || true
    compose up -d
    if ! wait_healthy; then
      compose stop
      restore_db
      if [[ -n $previous ]]; then
        docker tag "$previous" questhold-server:previous
        echo "QUESTHOLD_IMAGE=questhold-server:previous" >"$ETC/.env"
      fi
      compose up -d
      wait_healthy || true
      die rollback
    fi
  else
    download_binary "$OPT/questhold-server.new"
    systemctl stop questhold
    backup_db
    mv "$OPT/questhold-server" "$OPT/questhold-server.prev"
    mv "$OPT/questhold-server.new" "$OPT/questhold-server"
    systemctl start questhold
    if ! wait_healthy; then
      systemctl stop questhold
      mv "$OPT/questhold-server.prev" "$OPT/questhold-server"
      restore_db
      systemctl start questhold
      wait_healthy || true
      die rollback
    fi
  fi
  setup_auto_update
  write_state
  ok updated "$VERSION"
}

do_uninstall() {
  # shellcheck disable=SC1090 # written by this installer
  . "$STATE"
  # --unattended --uninstall is explicit enough; interactively, ask once more.
  $UNATTENDED || confirm uninstall_confirm n || die aborted
  remove_auto_update
  local keep=${QUESTHOLD_KEEP_DATA:-yes} default=y
  [[ $keep == no ]] && default=n
  if [[ $MODE == docker ]]; then
    compose down || true
  else
    systemctl disable --now questhold || true
    rm -f "$UNIT" "$OPT/questhold-server" "$OPT/questhold-server.prev"
    rmdir "$OPT" 2>/dev/null || true
    systemctl daemon-reload
  fi
  case ${PROXY:-none} in
    caddy)
      if [[ -f /etc/caddy/Caddyfile.before-questhold ]]; then
        mv /etc/caddy/Caddyfile.before-questhold /etc/caddy/Caddyfile
      fi
      systemctl reload caddy || true
      ;;
    nginx)
      rm -f "$NGINX_SITE"
      if nginx -t; then systemctl reload nginx; fi
      ;;
  esac
  if confirm keep_data "$default"; then
    rm -f "$STATE"
    ok kept "$ENV_FILE" "$DATA"
  else
    rm -rf "$ETC" "$DATA"
    id questhold >/dev/null 2>&1 && userdel questhold
  fi
  ok removed
}

# --- Main ------------------------------------------------------------------------------------

main() {
  local action=install
  for arg in "$@"; do
    case $arg in
      --update) action=update ;;
      --auto-update)
        action=auto-update
        UNATTENDED=true
        ;;
      --uninstall) action=uninstall ;;
      --unattended) UNATTENDED=true ;;
      --help | -h)
        t usage
        echo
        exit 0
        ;;
      *)
        t usage >&2
        echo >&2
        exit 2
        ;;
    esac
  done
  detect_system
  touch "$LOG" && chmod 600 "$LOG"
  exec > >(tee -a "$LOG") 2>&1
  info log_at "$LOG"

  if [[ -f $STATE && $action == install ]]; then
    # shellcheck disable=SC1090 # written by this installer
    MODE=$(. "$STATE" && echo "$MODE")
    info existing "$MODE"
    $UNATTENDED && action=update
    if ! $UNATTENDED; then
      local choice
      read -r -p "$(t existing_choice) " choice </dev/tty
      case ${choice,,} in
        u*) action=update ;;
        r*) action=uninstall ;;
        *) exit 0 ;;
      esac
    fi
  fi
  if [[ $action != install && ! -f $STATE ]]; then die not_installed; fi
  case $action in
    install) do_install ;;
    update) do_update ;;
    auto-update) do_auto_update ;;
    uninstall) do_uninstall ;;
  esac
}

main "$@"
