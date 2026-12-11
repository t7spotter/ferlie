#!/usr/bin/env bash
# Re-record the README animations from the real editor.
#
# Usage: docs/media/tools/record.sh [scene ...]     (default: every scene)
#
# Needs: Xvfb, xterm, xdotool, ffmpeg, gifsicle, Python 3 with Pillow and numpy,
# and the JetBrains Mono font. FERLIE_BIN picks the binary to record; it defaults
# to target/release/ferlie and is built first if missing.
set -euo pipefail

root=$(cd "$(dirname "$0")/../../.." && pwd)
cd "$root"

: "${FERLIE_BIN:=$root/target/release/ferlie}"
if [ ! -x "$FERLIE_BIN" ]; then
    cargo build --locked --release
fi
export FERLIE_BIN
export MEDIA_WORK="${MEDIA_WORK:-${TMPDIR:-/tmp}/ferlie-media}"
export DISPLAY=:99

"$FERLIE_BIN" --version

Xvfb :99 -screen 0 1400x900x24 -nolisten tcp &
xvfb=$!
trap 'kill "$xvfb" 2>/dev/null || true' EXIT
sleep 1

if [ "$#" -eq 0 ]; then
    set -- hero mouse files find look screenshot
fi
python3 docs/media/tools/scenes.py "$@"
