#!/usr/bin/env bash
# Draws the README and CONTRIBUTING pictures into .github/assets/ from art.html
# (which uses the app screens in .github/assets/shots/), with headless Chrome.
#   scripts/readme-art/render.sh
set -euo pipefail

here="$(cd "$(dirname "$0")" && pwd)"
root="$(cd "$here/../.." && pwd)"
out="$root/.github/assets"
chrome="${CHROME:-/Applications/Google Chrome.app/Contents/MacOS/Google Chrome}"
profile="$(mktemp -d)"
trap 'rm -rf "$profile"' EXIT
mkdir -p "$out"

# shoot <file name> <art id> <light|dark> <width,height> <scale>
shoot() {
  "$chrome" --headless=new --disable-gpu --hide-scrollbars --no-first-run \
    --user-data-dir="$profile" --allow-file-access-from-files \
    --force-device-scale-factor="$5" --window-size="$4" \
    --virtual-time-budget=2000 \
    --screenshot="$out/$1.png" "file://$here/art.html?art=$2&theme=$3" >/dev/null 2>&1
  echo "  $1.png"
}

shoot hero-light hero light 1280,760 2
shoot hero-dark  hero dark  1280,760 2
for t in summary transcript actions ask search privacy; do shoot "tile-$t" "t-$t" light 1200,760 1; done
shoot facts-light facts light 1280,360 2
shoot facts-dark  facts dark  1280,360 2
shoot flow-light flow light 1280,230 2
shoot flow-dark  flow dark  1280,230 2
