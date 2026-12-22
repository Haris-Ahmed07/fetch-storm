#!/usr/bin/env bash
# Build the Linux packages (AppImage and .deb) into dist/.
# Needs cargo-packager: cargo install cargo-packager --locked
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT/crates/app/tools/linux"
cd "$ROOT"

if ! command -v cargo-packager >/dev/null 2>&1; then
  echo "cargo-packager is missing. Run: cargo install cargo-packager --locked" >&2
  exit 1
fi

# The packager copies these files, so a missing one must stop the build early.
# The AppImage ships the ffmpeg libraries too, so a missing libavcodec also fetches.
for tool in yt-dlp ffmpeg ffprobe ../lib/libavcodec.so.63 ../linux-deb/yt-dlp; do
  if [[ ! -x "$TOOLS_DIR/$tool" ]]; then
    "$ROOT/scripts/fetch-tools.sh"
    break
  fi
done

cargo build --release -p fetchstorm
# A stale package of another version must not stay in dist/.
rm -rf "$ROOT/dist"
# The packager config ships the xpi, so build it after dist/ is clean.
"$ROOT/scripts/build-xpi.sh"

# cargo-packager caches the AppImage tools with mode 0764. The current
# appimagetool rejects that mode, so fix the cache and run once more.
cache_dir="${XDG_CACHE_HOME:-$HOME/.cache}/.cargo-packager/AppImage"
# The ffmpeg libraries have no rpath. linuxdeploy checks their dependencies
# and fails with "Could not find dependency" unless it can find the siblings.
package() {
  LD_LIBRARY_PATH="$ROOT/crates/app/tools/lib${LD_LIBRARY_PATH:+:$LD_LIBRARY_PATH}" \
    cargo packager --release --config "$ROOT/packager.linux.toml"
}
if ! package; then
  if [[ ! -d "$cache_dir" ]]; then
    exit 1
  fi
  chmod a+rx "$cache_dir"/*
  package
fi
ls -lh "$ROOT/dist"
