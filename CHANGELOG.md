# Changelog

All notable changes are listed here. The format follows [Keep a Changelog](https://keepachangelog.com/en/1.1.0/), and the project uses [Semantic Versioning](https://semver.org/).

## [0.1.0] - 2026-12-22

First public release, planned as 0.1.0. The date is set when the `v0.1.0` tag is pushed.

### Added

- Multi-part HTTP downloads with pause, resume and restart-safe resume.
- Progress on each row: downloaded and total size, percent, speed and time left.
- Priorities (High, Normal, Low) with bandwidth sharing and preemption.
- Global speed limit and a scheduler with start and stop time, days and a finish action.
- Categories with optional sorting into folders, and search.
- Video, playlist and channel downloads as MP4 or MP3, with a browser login option.
- Video downloads can include several subtitle languages, a chosen audio language or all audio tracks, merged into one file. FetchStorm saves it as MKV when tracks need it, and notes any track the site did not have.
- Finished downloads show how long they ran and their average speed, in the list and in History.
- Torrents and magnet links with file selection.
- Checksum check (sha256, sha1, md5), batch pattern links, links from a web page, and refresh of an expired link.
- History with stats charts, dark and light theme, clipboard watch, tray icon, notifications and an update check.
- Phone remote over the LAN, off by default and protected by a PIN.
- Browser extension for Chrome, Edge, Brave and Firefox.
- Packages: AppImage and .deb for Ubuntu, NSIS setup, .msi and portable .zip for Windows.

### Fixed

- The close button now quits the app and frees its ports. "Close to tray" is off by default. When downloads run, a dialog asks before the app quits. The running downloads pause.
- The browser bridge uses the first free port from 51735 to 51744, so a second user account on the same computer can run the app. The extension pairs with the app once, and the app asks the user to allow it. All bridge routes except `/hello` and `/pair` need the token. Settings > Extension shows the paired browsers and can forget them.
- Opening the app a second time as the same user shows the first window and exits, instead of starting a second process on the same database.
- The phone remote shows a clear error in Settings when its port is busy, and does not change the port by itself.
- The tray menu items Show, Pause all, Resume all and Quit now work on Linux. The menu clicks arrived as a different event type that the app did not listen to.
