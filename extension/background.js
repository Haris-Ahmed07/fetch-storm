/** Background script: context menu entry and optional capture of browser downloads. */

// Chrome loads bridge.js here. Firefox lists it in the manifest instead.
if (typeof importScripts === "function") {
  importScripts("bridge.js");
}

const api = globalThis.browser ?? globalThis.chrome;
const MENU_ID = "fetchstorm-download";
const SENDABLE_URL = /^(https?:|magnet:)/i;
const BADGE_CLEAR_MS = 3000;
const BADGE_OK_COLOR = "#2F6FEB";
const BADGE_WARN_COLOR = "#B45309";
const BADGE_ERROR_COLOR = "#DC2626";

/**
 * Shows a short badge on the toolbar icon, then clears it.
 * @param {string} text Badge text.
 * @param {string} color Badge background color.
 */
function showBadge(text, color) {
  api.action.setBadgeBackgroundColor({ color });
  api.action.setBadgeText({ text });
  setTimeout(() => api.action.setBadgeText({ text: "" }), BADGE_CLEAR_MS);
}

/**
 * Picks the link a context menu click refers to.
 * @param {object} info Click info from the contextMenus API.
 * @returns {string | undefined} The link, media or page address.
 */
function targetUrl(info) {
  return info.linkUrl || info.srcUrl || info.pageUrl;
}

api.runtime.onInstalled.addListener(() => {
  api.contextMenus.removeAll(() => {
    api.contextMenus.create({
      id: MENU_ID,
      title: "Download with FetchStorm",
      contexts: ["link", "image", "video", "audio", "page"],
    });
  });
});

api.contextMenus.onClicked.addListener(async (info, tab) => {
  const url = targetUrl(info);
  if (!url || !SENDABLE_URL.test(url)) {
    showBadge("?", BADGE_WARN_COLOR);
    return;
  }
  // The user asked for this, so it may wait for the pairing dialog in the app.
  const sent = await sendToApp([url], tab && tab.url, true);
  if (sent) {
    showBadge("OK", BADGE_OK_COLOR);
  } else {
    showBadge("!", BADGE_ERROR_COLOR);
  }
});

api.downloads.onCreated.addListener(async (item) => {
  const stored = await api.storage.local.get(CAPTURE_KEY);
  if (!stored[CAPTURE_KEY] || !SENDABLE_URL.test(item.url)) {
    return;
  }
  // Cancel only after the app accepted the link, so a closed app never loses a download.
  // No pairing wait here: the browser keeps the download until the app accepts the link.
  const sent = await sendToApp([item.url], item.referrer || undefined, false);
  if (!sent) {
    return;
  }
  await api.downloads.cancel(item.id);
  await api.downloads.erase({ id: item.id });
});
