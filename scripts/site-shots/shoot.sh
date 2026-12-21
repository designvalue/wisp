#!/usr/bin/env bash
# Takes the website's screenshots of the real Wisp UI with sample data.
#
#   pnpm dev                                  # the UI on http://localhost:1420 (leave it running)
#   scripts/site-shots/shoot.sh               # every shot, into .site/assets/shots/
#   scripts/site-shots/shoot.sh ask memory    # only these
#
# Uses headless Google Chrome with a throwaway profile; your own Chrome profile
# is never touched. Nothing is installed or downloaded, and the only address
# opened is the local dev server.
set -euo pipefail

ROOT="$(cd "$(dirname "$0")/../.." && pwd)"
# The site lives on the `website` branch; check it out once with
#   git worktree add .site website
export OUT="${OUT:-$ROOT/.site/assets/shots}"
export URL="${URL:-http://localhost:1420/scripts/site-shots/index.html}"
export CHROME="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
export TMP="${SHOTS_TMP:-${TMPDIR:-/tmp}/wisp-site-shots}"
# The main window in CSS pixels; the PNGs are twice that, as on a Retina screen.
export SIZE="${SIZE:-1120,740}"

[ -d "$(dirname "$OUT")" ] || { echo "No site checkout at $(dirname "$(dirname "$OUT")"). Run: git worktree add .site website (or set OUT=…)" >&2; exit 1; }
[ -x "$CHROME" ] || { echo "Google Chrome not found at $CHROME (set CHROME=…)" >&2; exit 1; }
command -v node >/dev/null || { echo "Node.js is needed (the same one pnpm uses)." >&2; exit 1; }
curl -fsS -o /dev/null "$URL" || { echo "The UI is not running at $URL. Start it with: pnpm dev" >&2; exit 1; }

exec node "$ROOT/scripts/site-shots/shoot.mjs" "$@"
