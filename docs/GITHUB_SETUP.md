# GitHub setup checklist

Steps for the owner after the first push to https://github.com/Haris-Ahmed07/fetch-storm.

## Repository settings

1. Open Settings, then General. Set the description:
   `Download manager for files, videos and torrents. Rust and Dioxus, with yt-dlp, FFmpeg and a browser extension.`
2. Set the website to the repository URL, or leave it empty.
3. Add these topics: `rust`, `download-manager`, `downloader`, `dioxus`, `yt-dlp`, `torrent`, `bittorrent`, `video-downloader`, `desktop-app`, `browser-extension`, `linux`, `windows`, `ffmpeg`, `open-source`.
4. Under Features, turn on Discussions.
5. Open Settings, then Code security. Turn on Private vulnerability reporting, Dependabot alerts and Dependabot security updates.
6. Open Settings, then General, Social preview. Upload `docs/assets/social-preview.png`.

## First release

1. Check that `version` in `Cargo.toml` is `0.1.0`.
2. In `CHANGELOG.md`, rename Unreleased to `0.1.0` and add the release date.
3. Commit the change, then push the tag:
   ```
   git tag v0.1.0
   git push origin v0.1.0
   ```
4. Open the Actions tab. The Release workflow builds the Ubuntu and Windows packages and creates the GitHub release.
5. Download the Windows packages and test them. They have not been tested by hand.

## Sign the Firefox add-on later

1. Create API keys at https://addons.mozilla.org/developers/addon/api/key/.
2. Install web-ext: `npm install --global web-ext`.
3. Run `scripts/build-xpi.sh`, then unpack `dist/fetchstorm-firefox.xpi` into a work folder.
4. In that folder, run:
   ```
   web-ext sign --channel=unlisted \
     --api-key="$WEB_EXT_API_KEY" \
     --api-secret="$WEB_EXT_API_SECRET"
   ```
5. Attach the signed `.xpi` from `web-ext-artifacts/` to the release.

Keep the keys in environment variables. Never commit them.
