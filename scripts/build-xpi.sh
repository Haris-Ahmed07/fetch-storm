#!/usr/bin/env bash
# Zip extension/ into dist/fetchstorm-firefox.xpi with the Firefox manifest.
# The result is unsigned. See extension/README.md for signing.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
SRC="$ROOT/extension"
OUT_DIR="$ROOT/dist"
OUT="$OUT_DIR/fetchstorm-firefox.xpi"

command -v zip >/dev/null || { echo "error: zip is not installed" >&2; exit 1; }

stage="$(mktemp -d)"
trap 'rm -rf "$stage"' EXIT

cp -r "$SRC"/. "$stage"/
# Firefox needs its own manifest at the root of the package.
cp "$SRC/firefox/manifest.json" "$stage/manifest.json"
rm -rf "$stage/firefox" "$stage/README.md"

mkdir -p "$OUT_DIR"
rm -f "$OUT"
(cd "$stage" && zip -qr -X "$OUT" .)
echo "Built $OUT"
