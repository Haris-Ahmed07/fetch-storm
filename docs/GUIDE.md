# FetchStorm guide

The full reference for FetchStorm. The [README](../README.md) has the short version.

- [Browser extension](#browser-extension)
- [Phone remote](#phone-remote)
- [Build from source](#build-from-source)

## Browser extension

The app must be running. The extension talks to it on `127.0.0.1`, on the first free port from 51735 to 51744. This lets two user accounts on one computer each run the app.

The first time, the extension asks to pair. The app shows "A browser extension wants to send downloads to FetchStorm. Allow?". Click Allow. Only paired browsers can send downloads. Settings > Extension shows how many browsers are paired and has a Forget all button.

Chrome, Edge and Brave

1. Open `chrome://extensions` (`edge://extensions` or `brave://extensions`).
2. Turn on Developer mode.
3. Click Load unpacked and select the `extension` folder. Release packages include this folder.
4. Open the toolbar popup. Approve the connection in the FetchStorm window. The popup then says Connected.

Firefox

The add-on is not signed yet, so Firefox keeps it only until you close the browser.

1. Run `scripts/build-xpi.sh`, or take `fetchstorm-firefox.xpi` from a release package.
2. Open `about:debugging#/runtime/this-firefox`.
3. Click Load Temporary Add-on and select `extension/firefox/manifest.json` or the `.xpi` file.

More detail, including host permissions in Firefox, is in [extension/README.md](../extension/README.md).

## Phone remote

The remote lets a phone on the same network watch and steer downloads. It is off by default and accepts LAN addresses only.

1. Open Settings and choose Phone remote.
2. Set a port (default 51736) and turn it on, then save.
3. Scan the QR code or type the address on your phone.
4. Enter the PIN shown in Settings.

After repeated wrong PINs, the client address is locked out for 5 minutes.

## Build from source

You need Rust (stable). Run `scripts/fetch-tools.sh` once. It downloads yt-dlp, ffmpeg and ffprobe into `crates/app/tools/` and checks their checksums.

Ubuntu

```
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
  libssl-dev pkg-config libayatana-appindicator3-dev
scripts/fetch-tools.sh
cargo run -p fetchstorm
```

Windows

Install Rust with the MSVC toolchain and Git for Windows. Run the same two commands, `scripts/fetch-tools.sh` and `cargo run -p fetchstorm`, in Git Bash. The Dioxus desktop app uses the WebView2 runtime, which Windows 11 includes.

Packages

```
cargo install cargo-packager --locked
scripts/package-linux.sh      # AppImage and .deb into dist/
scripts/package-windows.sh    # setup .exe, .msi and .zip into dist/ (Git Bash)
```

Pushing a tag that starts with `v` runs the release workflow. It builds both platforms and creates a GitHub release.

