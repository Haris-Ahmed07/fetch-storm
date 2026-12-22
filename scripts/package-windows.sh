#!/usr/bin/env bash
# Build the Windows packages (NSIS setup, .msi and portable .zip) into dist/.
# Run it in Git Bash on Windows. Needs cargo-packager.
set -euo pipefail

ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT/crates/app/tools/windows"
cd "$ROOT"

for tool in yt-dlp.exe ffmpeg.exe ffprobe.exe avcodec-63.dll; do
  if [[ ! -f "$TOOLS_DIR/$tool" ]]; then
    "$ROOT/scripts/fetch-tools.sh"
    break
  fi
done

cargo build --release -p fetchstorm
rm -rf "$ROOT/dist"
# The packager config ships the xpi, so build it after dist/ is clean.
"$ROOT/scripts/build-xpi.sh"
cargo packager --release --config "$ROOT/packager.windows.toml"

# The portable build is the exe, the tools and the ffmpeg DLLs in one folder.
version="$(cargo pkgid -p fetchstorm | sed 's/.*[#@]//')"
portable="fetchstorm_${version}_x64_portable"
stage="$ROOT/dist/$portable"
mkdir -p "$stage"
cp "$ROOT/target/release/fetchstorm.exe" "$TOOLS_DIR"/*.exe "$TOOLS_DIR"/*.dll "$ROOT/LICENSE" \
  "$ROOT/THIRD_PARTY_NOTICES.md" "$ROOT/dist/fetchstorm-firefox.xpi" "$stage/"
cp -r "$ROOT/extension" "$stage/extension"
(cd "$ROOT/dist" && powershell -NoProfile -Command \
  "Compress-Archive -Path '$portable' -DestinationPath '$portable.zip'")
rm -rf "$stage"
ls -l "$ROOT/dist"
