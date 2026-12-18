#!/usr/bin/env bash
# The server of the Playwright tests, on the port $1: the debug melodico binary of this checkout, which reads
# web/build, with a small synthetic library (synthlib, profile edge) and the admin E2E_USERNAME with the
# password E2E_PASSWORD (tests/user.ts). Build both binaries first: cargo build -p melodico-server -p synthlib.
set -euo pipefail
port=${1:?usage: tests/server.sh PORT}
root=$(cd "$(dirname "$0")/../.." && pwd)
dir=$(mktemp -d)
trap 'rm -rf "$dir"' EXIT
# Playwright stops the server with SIGTERM to its process group (playwright.config.ts): melodico stops, then
# the EXIT trap runs.
trap 'exit 143' TERM INT
"$root/target/debug/synthlib" --profile edge --out "$dir/music" >/dev/null
"$root/target/debug/synthlib" --profile audiobooks --out "$dir/books" >/dev/null
# A tone of 60 s for the player (tests/player.spec.ts): the tracks of the edge profile last 1 to 3 s.
mkdir "$dir/music/Player"
ffmpeg -nostdin -loglevel error -f lavfi -i sine=frequency=440:duration=60 -metadata title=Lungo \
  "$dir/music/Player/01 - Lungo.flac"
printf '%s' "$E2E_PASSWORD" >"$dir/admin-password"
# Only the variables below configure the server: none of the environment, such as the key of an AI provider.
for name in $(compgen -e); do
  if [[ $name == MELODICO_* ]]; then unset "$name"; fi
done
# Nothing leaves the machine: radio-browser and Deezer are a closed local port, and no job starts
# at its time (the weekly radio catalog, the nightly scan and backup). The scan and the backup of the start
# still run once, as on a new server.
MELODICO_RADIO_BROWSER__SERVERS='["http://127.0.0.1:9/"]' \
  MELODICO_DEEZER__API_URL=http://127.0.0.1:9/ \
  MELODICO_JOBS__SCHEDULED=false \
  MELODICO_DATA_DIR="$dir/data" \
  MELODICO_AUDIOBOOKS_DIR="$dir/books" \
  MELODICO_MUSIC_DIR="$dir/music" \
  MELODICO_LISTEN="127.0.0.1:$port" \
  MELODICO_INITIAL_ADMIN__USERNAME="$E2E_USERNAME" \
  MELODICO_INITIAL_ADMIN__PASSWORD_FILE="$dir/admin-password" \
  "$root/target/debug/melodico" serve &
server=$!
trap 'kill "$server" 2>/dev/null; wait "$server"; exit 143' TERM INT
# The radio catalog (tests/radio.sql), once melodico has made the database; the radio tests wait for it.
until curl -sf "http://127.0.0.1:$port/healthz" >/dev/null; do sleep 0.2; done
sqlite3 -cmd '.timeout 30000' "$dir/data/melodico.db" <"$(dirname "$0")/radio.sql"
wait "$server"
