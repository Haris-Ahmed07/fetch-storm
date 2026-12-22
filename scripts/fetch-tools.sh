#!/usr/bin/env bash
# Download a pinned yt-dlp, ffmpeg and ffprobe for Linux and Windows into
# crates/app/tools/<os>/. The Linux ffmpeg libraries go to crates/app/tools/lib/.
# Each file is checked against the release checksums.
set -euo pipefail

# Pinned so builds are repeatable. Change it on purpose to upgrade.
YT_DLP_VERSION="${YT_DLP_VERSION:-2026.12.12}"
BASE_URL="https://github.com/yt-dlp/yt-dlp/releases/download/$YT_DLP_VERSION"
# LGPL builds, so they ship next to our MIT app without GPL terms.
FFMPEG_BRANCH="${FFMPEG_BRANCH:-9.1}"
FFMPEG_URL="https://github.com/BtbN/FFmpeg-Builds/releases/download/latest"
ROOT="$(cd "$(dirname "${BASH_SOURCE[0]}")/.." && pwd)"
TOOLS_DIR="$ROOT/crates/app/tools"

work_dir="$(mktemp -d)"
trap 'rm -rf "$work_dir"' EXIT

download() {
  curl --fail --silent --show-error --location --output "$2" "$BASE_URL/$1"
}

verify() {
  local asset="$1" file="$2" expected actual
  expected="$(awk -v name="$asset" '$2 == name || $2 == "*" name { print $1 }' "$work_dir/SHA2-256SUMS")"
  if [[ -z "$expected" ]]; then
    echo "No checksum found for $asset" >&2
    exit 1
  fi
  actual="$(sha256sum "$file" | awk '{ print $1 }')"
  if [[ "$expected" != "$actual" ]]; then
    echo "Checksum mismatch for $asset" >&2
    exit 1
  fi
}

fetch_tool() {
  local asset="$1" os="$2" target="$3"
  echo "Fetching $asset"
  download "$asset" "$work_dir/$asset"
  verify "$asset" "$work_dir/$asset"
  mkdir -p "$TOOLS_DIR/$os"
  install -m 755 "$work_dir/$asset" "$TOOLS_DIR/$os/$target"
}

# Verifies against checksums.sha256, then unpacks ffmpeg and ffprobe.
# The "shared" build keeps the code in libav* libraries that both programs
# load. The static build has that code twice, once in each program.
# Linux: the programs go to tools/linux and the libraries to tools/lib.
# The programs have the rpath $ORIGIN/../lib, so they find the libraries there.
# Windows: the DLLs go next to the exe files.
fetch_ffmpeg() {
  local os="$1" platform="$2" ext="$3" exe="$4"
  local asset="ffmpeg-n$FFMPEG_BRANCH-latest-$platform-lgpl-shared-$FFMPEG_BRANCH.$ext"
  local base="${asset%."$ext"}" expected actual
  echo "Fetching $asset"
  curl --fail --silent --show-error --location --output "$work_dir/$asset" "$FFMPEG_URL/$asset"
  expected="$(awk -v name="$asset" '$2 == name { print $1 }' "$work_dir/ffmpeg.sha256")"
  actual="$(sha256sum "$work_dir/$asset" | awk '{ print $1 }')"
  if [[ -z "$expected" || "$expected" != "$actual" ]]; then
    echo "Checksum mismatch for $asset" >&2
    exit 1
  fi
  mkdir -p "$TOOLS_DIR/$os"
  if [[ "$ext" == "zip" ]]; then
    unzip -q -o "$work_dir/$asset" "$base/bin/ffmpeg$exe" "$base/bin/ffprobe$exe" "$base/bin/*.dll" -d "$work_dir"
    install -m 755 "$work_dir/$base/bin/ffmpeg$exe" "$work_dir/$base/bin/ffprobe$exe" "$TOOLS_DIR/$os/"
    install -m 644 "$work_dir/$base"/bin/*.dll "$TOOLS_DIR/$os/"
  else
    tar -xJf "$work_dir/$asset" -C "$work_dir" "$base/bin/ffmpeg" "$base/bin/ffprobe" "$base/lib"
    install -m 755 "$work_dir/$base/bin/ffmpeg" "$work_dir/$base/bin/ffprobe" "$TOOLS_DIR/$os/"
    install_linux_libs "$work_dir/$base/lib" "$TOOLS_DIR/lib"
  fi
}

# Copy each library under its soname (libavcodec.so.63). The archive has the
# real file plus symlinks. Copies keep the package free of symlinks and duplicates.
install_linux_libs() {
  local src="$1" dest="$2" lib soname
  rm -rf "$dest"
  mkdir -p "$dest"
  for lib in "$src"/lib*.so.*.*.*; do
    [[ -L "$lib" ]] && continue
    soname="$(basename "$lib" | sed 's/\(\.so\.[0-9]*\)\..*/\1/')"
    install -m 755 "$lib" "$dest/$soname"
  done
}

download "SHA2-256SUMS" "$work_dir/SHA2-256SUMS"
curl --fail --silent --show-error --location --output "$work_dir/ffmpeg.sha256" "$FFMPEG_URL/checksums.sha256"
# Windows cannot unpack the symlinks in the Linux ffmpeg archive, so each OS fetches only its own tools.
case "$(uname -s)" in
  MINGW* | MSYS* | CYGWIN*)
    fetch_tool "yt-dlp.exe" "windows" "yt-dlp.exe"
    fetch_ffmpeg "windows" "win64" "zip" ".exe"
    ;;
  *)
    fetch_tool "yt-dlp_linux" "linux" "yt-dlp"
    # The .deb ships this 3 MB zipapp, not the 41 MB binary. It needs python3 3.9 or later.
    fetch_tool "yt-dlp" "linux-deb" "yt-dlp"
    fetch_ffmpeg "linux" "linux64" "tar.xz" ""
    ;;
esac
echo "Done. Tools are in $TOOLS_DIR"
