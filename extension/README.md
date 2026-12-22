# FetchStorm browser extension

This extension sends download links from your browser to the FetchStorm app.
The app must be open. The extension talks to the app on `127.0.0.1`.
The app uses the first free port from 51735 to 51744. The extension finds it by itself.
No data leaves your computer.

## Pairing

Only a paired browser can send links to the app.

1. Open the toolbar popup. The popup says "Approve the connection in the FetchStorm window".
2. Open the FetchStorm window. Click Allow.
3. The popup says "Connected".

The extension keeps the port, the app id and a secret token in the browser. It looks for the app again by its id when the port changes.
If the app forgets the pairing, the extension pairs again.
Settings > Extension in the app shows how many browsers are paired. Click Forget all to remove them.

If two user accounts run FetchStorm, the extension asks every app it finds. Approve it in your own window. The extension keeps the first approval.

## What it does

- Right-click a link, image, video, audio or page. Choose "Download with FetchStorm".
- Open the toolbar popup to see if the app is reachable and paired.
- Turn on "Capture downloads" in the popup. The extension then sends browser downloads to the app.
- If the app does not answer, the browser download continues as normal.
- "Capture downloads" is off by default.

## Load in Chrome, Edge or Brave

1. Open the extensions page. Chrome: `chrome://extensions`. Edge: `edge://extensions`. Brave: `brave://extensions`.
2. Turn on "Developer mode".
3. Click "Load unpacked".
4. Select the `extension` folder of this project.
5. Pin the FetchStorm icon to the toolbar.
6. Open the popup. Make sure it says "Connected".

The browser can show a warning about developer mode extensions. Keep the extension on. Do not click "Remove".

## Load in Firefox (unsigned, temporary)

1. Run `scripts/build-xpi.sh`. The file `dist/fetchstorm-firefox.xpi` appears.
2. Open `about:debugging#/runtime/this-firefox`.
3. Click "Load Temporary Add-on".
4. Select `extension/firefox/manifest.json`, or the `.xpi` file.

Firefox removes a temporary add-on when it closes. Sign the add-on to keep it. See the next section.

## Firefox host permission

Firefox does not always grant host access at install. If the popup says "App not reachable" while the app is open:

1. Open `about:addons`.
2. Open the FetchStorm add-on and select the "Permissions" tab.
3. Allow access to `127.0.0.1`.

## Sign the Firefox add-on

Release Firefox accepts only signed add-ons. Signing is free. It needs the owner's account on addons.mozilla.org.

1. Sign in at `https://addons.mozilla.org/developers/addon/api/key/`.
2. Create API credentials. Copy the JWT issuer and the JWT secret.
3. Install web-ext: `npm install --global web-ext`.
4. Run `scripts/build-xpi.sh`.
5. Unpack the `.xpi` into a work folder, or copy `extension/` there and replace `manifest.json` with `extension/firefox/manifest.json`.
6. Run this command in the work folder. Use the owner's keys.

```
web-ext sign --channel=unlisted \
  --api-key="$WEB_EXT_API_KEY" \
  --api-secret="$WEB_EXT_API_SECRET"
```

7. Wait for the command to finish. The signed `.xpi` appears in `web-ext-artifacts/`.
8. Open the signed `.xpi` in Firefox to install it.

Never put the keys in a file in this repository. Keep them in environment variables.
