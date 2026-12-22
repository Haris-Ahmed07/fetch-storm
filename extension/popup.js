/** Popup: shows whether the app answers and stores the capture switch. */

const api = globalThis.browser ?? globalThis.chrome;
const statusEl = document.getElementById("status");
const captureEl = document.getElementById("capture");

const STATUS_TEXT = {
  down: "App not reachable. Open FetchStorm.",
  waiting: "Approve the connection in the FetchStorm window",
  denied: "Not approved. Open this popup again to retry.",
};

/**
 * Writes one state into the status line.
 * @param {"connected" | "waiting" | "denied" | "down"} state The state to show.
 * @param {string} [version] App version, shown when connected.
 */
function render(state, version) {
  statusEl.textContent =
    state === "connected" ? `Connected to FetchStorm ${version}`.trim() : STATUS_TEXT[state];
  statusEl.className = state === "connected" ? "status ok" : "status down";
}

/** Writes the connection state of the app into the status line. */
async function showStatus() {
  // The check can wait for the user, so the waiting text appears as soon as the pairing starts.
  const watcher = setInterval(async () => {
    if (await isWaiting()) {
      render("waiting");
    }
  }, 300);
  try {
    const result = await checkConnection();
    render(result.state, result.version);
  } finally {
    clearInterval(watcher);
  }
}

/** Restores the saved state of the capture switch. */
async function loadToggle() {
  const stored = await api.storage.local.get(CAPTURE_KEY);
  captureEl.checked = Boolean(stored[CAPTURE_KEY]);
}

captureEl.addEventListener("change", () => {
  api.storage.local.set({ [CAPTURE_KEY]: captureEl.checked });
});

showStatus();
loadToggle();
