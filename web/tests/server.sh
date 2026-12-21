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
if [[ ${SCREENSHOTS:-} == 1 ]]; then
  bash "$root/web/tests/artwork/library.sh" "$dir/music"
else
  "$root/target/debug/synthlib" --profile edge --out "$dir/music" >/dev/null
  # A tone of 60 s for the player (tests/player.spec.ts): the tracks of the edge profile last 1 to 3 s.
  mkdir "$dir/music/Player"
  ffmpeg -nostdin -loglevel error -f lavfi -i sine=frequency=440:duration=60 -metadata title=Lungo \
    "$dir/music/Player/01 - Lungo.flac"
  mkdir "$dir/music/Senza pause"
  tone() {
    ffmpeg -nostdin -loglevel error -f lavfi -i sine=frequency=440:sample_rate=44100:duration=16 \
      -af "$3" -metadata album="Senza pause" -metadata title="$2" -metadata track="$1" \
      -metadata REPLAYGAIN_TRACK_GAIN="-6.02 dB" -metadata REPLAYGAIN_TRACK_PEAK=0.5 \
      -metadata REPLAYGAIN_ALBUM_GAIN="-3.01 dB" -metadata REPLAYGAIN_ALBUM_PEAK=0.7 \
      "$dir/music/Senza pause/0$1 - $2.flac"
  }
  tone 1 Prima atrim=end_sample=352800
  tone 2 Seconda atrim=start_sample=352800,asetpts=PTS-STARTPTS
fi
"$root/target/debug/synthlib" --profile audiobooks --out "$dir/books" >/dev/null
# Extend the last chapter for near-end completion and long skips. Keep the early file boundaries.
last="$dir/books/The Open Road/02.mp3"
ffmpeg -nostdin -loglevel error -stream_loop 149 -i "$last" -c copy "$dir/long.mp3"
mv "$dir/long.mp3" "$last"
printf '%s' "$E2E_PASSWORD" >"$dir/admin-password"
# Only the variables below configure the server: none of the environment, such as the key of an AI provider.
for name in "${!MELODICO_@}"; do
  unset "$name"
done
# Nothing leaves the machine: radio-browser and Deezer are a closed local port, and no job starts
# at its time (the weekly radio catalog, the nightly scan and backup). The scan and the backup of the start
# still run once, as on a new server.
MELODICO_RADIO_BROWSER__SERVERS='["http://127.0.0.1:9/"]' \
  MELODICO_DEEZER__API_URL=http://127.0.0.1:9/ \
  MELODICO_OPENLIBRARY__API_URL=http://127.0.0.1:9/ \
  MELODICO_OPENLIBRARY__COVERS_URL=http://127.0.0.1:9/ \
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
if [[ ${SCREENSHOTS:-} == 1 ]]; then
  sqlite3 -cmd '.timeout 30000' "$dir/data/melodico.db" \
    "INSERT INTO radio_history(user_id, station, started_at) VALUES (1, 'e2e-roma-jazz', unixepoch() - 3600)"
fi
wait "$server"
