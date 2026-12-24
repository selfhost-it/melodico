#!/usr/bin/env bash
# Synthetic library just for the README. Each cover belongs to the album with the same number; book.png is
# the cover of the audiobook.
set -euo pipefail
out=${1:?music directory}
books=${2:?audiobooks directory}
art=$(dirname "$0")
tmp=$(mktemp -d)
trap 'rm -rf "$tmp"' EXIT

album() {
  local number=$1 title=$2 artist=$3 year=$4 genre=$5
  local dir="$out/$title" track=0 song
  shift 5
  mkdir -p "$dir"
  cp "$art/$number.png" "$dir/cover.png"
  for song in "$@"; do
    track=$((track + 1))
    ffmpeg -nostdin -loglevel error -f lavfi \
      -i "sine=frequency=$((220 + number * 12 + track)):duration=$((176 + (number * 31 + track * 19) % 120))" \
      -metadata album="$title" -metadata artist="$artist" -metadata date="$year" -metadata genre="$genre" \
      -metadata track="$track" -metadata title="$song" "$dir/$track.flac"
  done
}

album 1 'Neon Tide' 'Halcyon Drive' 2024 Electronic 'Signal Fires' Glasswater Undertow Halogen \
  'Night Ferry' Saltlight 'Coastal Static' 'Lantern Code' 'Low Pressure' Afterhours 'Neon Tide'
album 2 'Lettere dal Nord' 'Marta Vinci' 2021 Folk 'Inverno a Oslo' Viaggio 'Il faro'
album 3 'Low Orbit' 'Kessler Ring' 2023 Electronic Perigee Drift 'Blue Shift'
album 4 'Saltwater Hymns' 'The Lanterns' 2019 Rock 'Harbour Lights' 'Cold Front' Shoals
album 5 Glasshouse 'Ivo Petrenko Trio' 2022 Jazz 'Blue Hour Waltz' Solstice 'Last Call'
album 6 Mezzanotte Caravella 2018 Folk 'Via dei Pescatori' Sirene Tramontana
album 7 'Paper Moons' 'June Arcade' 2020 Rock 'Static on the Radio' 'First Light' 'Over the Hill'
album 8 Fieldwork Odalys 2025 Ambient 'Moss, Stone' Reed 'Water Table'
album 9 'Static Bloom' 'Pale Signals' 2017 Rock Overpass 'Exit Signs' 'Red Light'
album 10 'Terra Bassa' 'Nuvola Nera' 2016 Folk Pianura 'Lungo il fiume' Nebbia
album 11 'Afterglow Tapes' 'Mira Sol' 2023 Electronic 'Cassette Summer' 'Rewind' 'Side B'
album 12 'Polar Lines' Northbound 2015 Ambient Isobar 'Clear Air' 'Slow Ice'
album 13 'Velvet Engine' 'Tamsin Hale' 2024 Rock 'Chrome Heart' 'Fast Lane' 'Long Way Home'
album 14 'Second Sun' 'Arcadia Club' 2021 Electronic 'Daylight Again' Circles 'Skyline'
album 15 'Quiet Machines' 'Ludo Ferrante' 2022 Jazz 'Idle Loop' 'Night Train' Steps
album 16 Driftwood 'Sea of Tin' 2014 Ambient 'Low Tide' 'White Sand' 'Sea Glass'

# The audiobook to resume on Home: one M4B of about seven hours, one chapter per argument. Ten seconds of
# AAC are encoded once and repeated without encoding them again.
book() {
  local title=$1 dir="$books/$1" meta="$tmp/chapters.ffmetadata" start=0 n=0 length chapter
  shift
  mkdir -p "$dir"
  cp "$art/book.png" "$dir/cover.png"
  printf ';FFMETADATA1\nalbum=%s\nalbum_artist=Ada North\ncomposer=Mia Vale\ngenre=Fiction\ndate=2023\n' \
    "$title" >"$meta"
  for chapter in "$@"; do
    n=$((n + 1))
    length=$(((1200 + n * 373 % 600) * 1000))
    printf '[CHAPTER]\nTIMEBASE=1/1000\nSTART=%d\nEND=%d\ntitle=%s\n' "$start" "$((start + length))" "$chapter" \
      >>"$meta"
    start=$((start + length))
  done
  ffmpeg -nostdin -loglevel error -f lavfi -i sine=frequency=196:duration=10 -c:a aac -ac 1 -ar 16000 -b:a 8k \
    "$tmp/part.m4a"
  ffmpeg -nostdin -loglevel error -stream_loop $((start / 10000)) -i "$tmp/part.m4a" -i "$meta" -map 0:a \
    -map_metadata 1 -map_chapters 1 -c copy -movflags use_metadata_tags "$dir/$title.m4b"
}

book 'The Keeper' 'Arrival' 'Fog Signal' 'Salt on the Glass' 'Night Watch' 'The Supply Boat' \
  'Letters from Shore' 'Low Tide' 'The Lamp Room' 'A Ship Without Lights' 'Storm Season' 'The Logbook' \
  'Gulls' 'Second Winter' 'The Inspector' 'Driftwood' 'Northern Lights' 'The Last Watch' 'Landfall'
