#!/usr/bin/env bash
# Generate an Easy osu!standard difficulty with Mapperatorinator V32.
# Usage: [SONG=song/dir TITLE=.. ARTIST=.. OUT=output/name] ./generate_easy.sh [seed] [star_rating]
# Defaults to the doggirl anthem in song/.
set -euo pipefail
ROOT="$(cd "$(dirname "$0")" && pwd)"
SEED="${1:-42}"
SR="${2:-1.4}"  # model overshoots: 1.8 target -> ~2.4 actual on a 188 BPM song
SONG="$ROOT/${SONG:-song}"
OUT="$ROOT/${OUT:-output}"
TITLE="${TITLE:-doggirl anthem (Remix)}"
ARTIST="${ARTIST:-astrid}"
BG="$(ls "$SONG"/*.jpg | head -1)"
source "$ROOT/.venv/bin/activate"
cd "$ROOT/Mapperatorinator"

python inference.py -cn v32 \
  audio_path="'$SONG/audio.mp3'" \
  output_path="'$OUT/seed$SEED'" \
  background="'$BG'" \
  gamemode=0 \
  difficulty="$SR" \
  year=2023 \
  descriptors="['style/clean']" \
  cfg_scale=2.0 \
  hp_drain_rate=3 circle_size=3 overall_difficulty=3 approach_rate=4 \
  slider_multiplier=1.0 \
  title="'$TITLE'" \
  artist="'$ARTIST'" \
  creator="'Mapperatorinator'" \
  version="'Easy (AI, seed $SEED)'" \
  seed="$SEED" \
  export_osz=true
