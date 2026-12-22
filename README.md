<div align="center">

<img src="docs/assets/logo.svg" alt="FetchStorm logo" width="96" height="96">

# FetchStorm

**A fast, private download manager for files, videos and torrents.**

[![License: MIT](https://img.shields.io/badge/license-MIT-blue.svg)](LICENSE)
[![Release](https://img.shields.io/github/v/release/Haris-Ahmed07/fetch-storm?include_prereleases)](https://github.com/Haris-Ahmed07/fetch-storm/releases)
[![CI](https://github.com/Haris-Ahmed07/fetch-storm/actions/workflows/ci.yml/badge.svg)](https://github.com/Haris-Ahmed07/fetch-storm/actions/workflows/ci.yml)
[![Platforms](https://img.shields.io/badge/platforms-Ubuntu%20%7C%20Windows-lightgrey)](#download)
[![Rust](https://img.shields.io/badge/rust-stable-orange.svg)](https://www.rust-lang.org)
[![Downloads](https://img.shields.io/github/downloads/Haris-Ahmed07/fetch-storm/total)](https://github.com/Haris-Ahmed07/fetch-storm/releases)

[Why FetchStorm?](#why-fetchstorm) · [Features](#features) · [Screenshots](#screenshots) · [Download](#download) · [Quick start](#quick-start) · [FAQ](#faq) · [Guide](docs/GUIDE.md)

</div>

FetchStorm is a desktop download manager written in Rust. It downloads over HTTP in parallel parts, from video sites through yt-dlp, and from torrents. Everything runs on your own machine, with no account and no telemetry.

<p align="center">
  <img src="docs/screenshots/main-dark.png" alt="FetchStorm main window, dark theme" width="860">
</p>

## Why FetchStorm?

- **Fast.** Multi-part downloads with pause and resume, even after a restart or crash.
- **One app for everything.** Files, videos, playlists and torrents in one list.
- **Private.** No account, no telemetry, no ads. Your data stays on your machine.
- **Free and open source.** MIT licensed, for Ubuntu and Windows.

## Features

**Downloads**

- Multi-part HTTP downloads with pause and resume.
- Each row shows the size (for example `2.8 GB / 5.7 GB`), the percent, the speed and the time left.
- Three priorities (High, Normal, Low) share bandwidth 6:3:1. A higher priority can preempt a lower one.
- A global speed limit, and a scheduler with start and stop time, days and a finish action.
- Categories with optional folder sorting, and search across the list.
- Batch links from a pattern such as `file[001-200].jpg`, and links collected from a web page.
- Refresh an expired link without losing the partial file.
- Checksum check with sha256, sha1 or md5.

**Video and torrents**

- Videos, playlists and channels through yt-dlp, as MP4 (pick a quality) or MP3 (with cover art).
- Several subtitle languages and audio tracks in one file. FetchStorm checks that no track is missing.
- Optional browser login for sites that need one.
- Torrents and magnet links through librqbit, with file selection.

**App**

- History with stats charts, real run time and average speed.
- Dark and light theme, clipboard watch, tray icon, notifications and an update check.
- A browser extension for Chrome, Edge, Brave and Firefox ("Download with FetchStorm").
- A phone remote over your local network. It is off by default and needs a PIN.

## Screenshots

| | |
|---|---|
| ![Light theme](docs/screenshots/main-light.png) | ![Add links review](docs/screenshots/add-review.png) |
| ![Settings](docs/screenshots/settings.png) | ![Scheduler](docs/screenshots/scheduler.png) |
| ![History](docs/screenshots/history.png) | ![Browser extension helper](docs/screenshots/extension.png) |

## Download

Get the latest version from the [releases page](https://github.com/Haris-Ahmed07/fetch-storm/releases).

| Platform | File | How to install |
|---|---|---|
| Ubuntu (any distro) | `.AppImage` | `chmod +x FetchStorm*.AppImage`, then run it. Includes ffmpeg and yt-dlp. |
| Ubuntu / Debian | `.deb` | `sudo apt install ./fetchstorm_*.deb`. Needs `ffmpeg` and `python3` 3.9+. |
| Windows | `setup.exe` | Run the installer. |
| Windows | `.msi` / portable `.zip` | Run the `.msi`, or unzip and run `fetchstorm.exe`. |

The Windows packages are new. Please [report problems](https://github.com/Haris-Ahmed07/fetch-storm/issues).

## Quick start

1. Install FetchStorm from the table above and open it.
2. Click **Add links**, or drop a link into the window.
3. Review the list. For a video, pick MP4 or MP3 and a quality.
4. Choose a folder and a category, then start the download.
5. Use the buttons on a row to pause, resume or retry it.

To send downloads from your browser, install the extension. The steps are in the [guide](docs/GUIDE.md#browser-extension).

### Build from source

You need Rust (stable).

```bash
git clone https://github.com/Haris-Ahmed07/fetch-storm.git
cd fetch-storm
scripts/fetch-tools.sh        # downloads yt-dlp, ffmpeg and ffprobe
cargo run -p fetchstorm
```

On Ubuntu, install the system libraries first:

```bash
sudo apt-get install -y libwebkit2gtk-4.1-dev libgtk-3-dev libxdo-dev \
  libssl-dev pkg-config libayatana-appindicator3-dev
```

Windows and packaging steps are in the [guide](docs/GUIDE.md#build-from-source).

## FAQ

**Is it safe to use?**
Yes. The browser bridge listens on `127.0.0.1` only and refuses requests from web pages. The phone remote is off by default.

**Does it send any data?**
No. The only network call besides your downloads is the update check on GitHub releases.

**Can I use it from my phone?**
Yes. Turn on Phone remote in Settings, scan the QR code and enter the PIN. See the [guide](docs/GUIDE.md#phone-remote).

**Why is the Firefox add-on temporary?**
It is not signed yet. Firefox keeps it until you close the browser.

## Security

FetchStorm keeps its data on your machine. Only paired browsers can send downloads. After repeated wrong PINs, the phone remote locks the client out for 5 minutes. Report vulnerabilities as described in [SECURITY.md](SECURITY.md).

## Tech stack

- **Rust** with **Tokio** for the download engine
- **Dioxus 0.7** for the desktop UI
- **librqbit** for torrents, **yt-dlp** and **FFmpeg** for video
- **axum** for the browser bridge and the phone remote

## Project structure

```
crates/core/   download engine, torrents, video, scheduler, bridge, phone remote
crates/app/    Dioxus desktop UI
extension/     browser extension (Chrome, Edge, Brave, Firefox)
scripts/       tool download, packaging, icons
packaging/     desktop file template
docs/          guide, screenshots and assets
```

## Roadmap

- Sign the Firefox add-on.
- Publish the extension on the Chrome Web Store.
- Add a per-host connection limit.

## Contributing

Contributions are welcome. Read [CONTRIBUTING.md](CONTRIBUTING.md) first. This project follows the [Code of Conduct](CODE_OF_CONDUCT.md). Changes are listed in [CHANGELOG.md](CHANGELOG.md).

## Acknowledgements

- [yt-dlp](https://github.com/yt-dlp/yt-dlp) (The Unlicense), runs as a separate program.
- [FFmpeg](https://ffmpeg.org) (LGPL 2.1+), LGPL builds from BtbN.
- [librqbit](https://github.com/ikatson/rqbit) (Apache-2.0), the torrent engine.
- [Dioxus](https://dioxuslabs.com) (MIT or Apache-2.0), the UI framework.

Full notices are in [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).

## License

[MIT](LICENSE) © Haris Ahmed
