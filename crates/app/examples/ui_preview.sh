#!/usr/bin/env bash
# Render the UI preview pages and screenshot each at three window sizes.
# Usage: examples/ui_preview.sh [out_dir]
set -euo pipefail
export PATH="$HOME/.cargo/bin:$PATH"
out="${1:-target/ui-preview}"
cd "$(dirname "$0")/../../.."
mkdir -p "$out"
cargo run -q -p fetchstorm --example ui_preview -- "$out" >/dev/null
for page in "$out"/*.html; do
  name="$(basename "$page" .html)"
  for size in 1440x900 1100x700 720x480; do
    google-chrome --headless=new --disable-gpu --hide-scrollbars --virtual-time-budget=5000 \
      --window-size="${size/x/,}" --screenshot="$out/$name-$size.png" \
      "file://$page" >/dev/null 2>&1
  done
done
echo "Screenshots written to $out"
