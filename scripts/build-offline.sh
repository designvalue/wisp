#!/usr/bin/env bash
# Full offline installer (FR-01.11, PRD §19): the standard installer plus the
# models listed in models/offline.json, so Wisp works without ever going
# online. Each model is downloaded from its pinned source and checked against
# its SHA-256 (or copied from WISP_MODELS_FROM, also checked), then bundled;
# Wisp checks them again on first launch before using them.
#
#   scripts/build-offline.sh [extra `tauri build` arguments]
set -euo pipefail
ROOT="$(cd "$(dirname "$0")/.." && pwd)"
OUT="$ROOT/src-tauri/offline-models"
mkdir -p "$OUT"
IDS=$(python3 -I -c 'import json,sys; print(" ".join(json.load(open(sys.argv[1]))["models"]))' "$ROOT/models/offline.json")
cd "$ROOT/src-tauri"
for id in $IDS; do
  echo "== $id"
  if [ -n "${WISP_MODELS_FROM:-}" ]; then
    cargo run --quiet --release -p wisp-models --example fetch -- "$id" "$OUT" --from "$WISP_MODELS_FROM"
  else
    cargo run --quiet --release -p wisp-models --example fetch -- "$id" "$OUT"
  fi
done
cd "$ROOT"
pnpm tauri build --config src-tauri/tauri.offline.conf.json "$@"
