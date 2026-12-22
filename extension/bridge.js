/**
 * Shared helpers for the background script and the popup.
 * This is a plain script, not a module, so Chrome and Firefox can both load it.
 *
 * The app listens on the first free port from 51735 to 51744 and has a random instance id.
 * The extension pairs with it once. The user allows that in the app window. After that,
 * every request carries the token that the app gave back.
 */

const BRIDGE_HOST = "http://127.0.0.1";
const PORT_FIRST = 51735;
const PORT_LAST = 51744;
const APP_NAME = "fetchstorm";
const TOKEN_HEADER = "X-FetchStorm-Token";
const SCAN_TIMEOUT_MS = 1000;
const BRIDGE_TIMEOUT_MS = 3000;
// A little longer than the 120 seconds the app waits for the user.
const PAIR_TIMEOUT_MS = 125000;
const CAPTURE_KEY = "captureDownloads";
const PAIRING_KEY = "pairing";
const WAITING_KEY = "pairingSince";

const storageApi = (globalThis.browser ?? globalThis.chrome).storage.local;

/** Set while this script waits for the user to approve. Stops two pairings at once. */
let pairingInFlight = null;

/**
 * Calls one port of the local bridge.
 * @param {number} port Bridge port.
 * @param {string} path Request path, for example "/hello".
 * @param {RequestInit} [options] Fetch options.
 * @param {number} [timeoutMs] Time to wait before the call is cancelled.
 * @param {AbortSignal} [outerSignal] Cancels the call from outside.
 * @returns {Promise<Response>}
 */
async function bridgeFetch(port, path, options, timeoutMs = BRIDGE_TIMEOUT_MS, outerSignal) {
  // A timeout keeps a hung app from blocking the browser download.
  const controller = new AbortController();
  const timer = setTimeout(() => controller.abort(), timeoutMs);
  if (outerSignal) {
    outerSignal.addEventListener("abort", () => controller.abort(), { once: true });
  }
  try {
    return await fetch(`${BRIDGE_HOST}:${port}${path}`, { ...options, signal: controller.signal });
  } finally {
    clearTimeout(timer);
  }
}

/**
 * Asks one port who it is. It needs no token.
 * @param {number} port Bridge port.
 * @returns {Promise<{app: string, instance: string, version: string} | null>} The app, or null when it is not FetchStorm.
 */
async function hello(port) {
  try {
    const response = await bridgeFetch(port, "/hello", undefined, SCAN_TIMEOUT_MS);
    if (!response.ok) {
      return null;
    }
    const info = await response.json();
    return info && info.app === APP_NAME && typeof info.instance === "string" ? info : null;
  } catch (error) {
    return null;
  }
}

/**
 * Looks at every bridge port at once.
 * @returns {Promise<{port: number, instance: string, version: string}[]>} Every FetchStorm that answered.
 */
async function scanApps() {
  const ports = [];
  for (let port = PORT_FIRST; port <= PORT_LAST; port += 1) {
    ports.push(port);
  }
  const answers = await Promise.all(ports.map(async (port) => ({ port, info: await hello(port) })));
  return answers.filter((a) => a.info).map((a) => ({ port: a.port, ...a.info }));
}

/**
 * Reads the saved pairing.
 * @returns {Promise<{port: number, instance: string, token: string} | null>}
 */
async function getPairing() {
  const stored = await storageApi.get(PAIRING_KEY);
  const pairing = stored[PAIRING_KEY];
  return pairing && pairing.token && pairing.instance ? pairing : null;
}

/** Forgets the saved pairing, for example after the app refused its token. */
async function clearPairing() {
  await storageApi.remove(PAIRING_KEY);
}

/**
 * Finds the app of the saved pairing. The port can change between runs,
 * so a port that answers with another instance id sends the search over all ports.
 * @returns {Promise<{port: number, instance: string, token: string, version: string} | null>} The pairing with its current port, or null when that app does not run.
 */
async function locateApp() {
  const pairing = await getPairing();
  if (!pairing) {
    return null;
  }
  let found = await hello(pairing.port);
  let port = pairing.port;
  if (!found || found.instance !== pairing.instance) {
    const match = (await scanApps()).find((app) => app.instance === pairing.instance);
    if (!match) {
      return null;
    }
    found = match;
    port = match.port;
  }
  const located = { ...pairing, port, version: found.version };
  if (port !== pairing.port) {
    await storageApi.set({ [PAIRING_KEY]: { port, instance: pairing.instance, token: pairing.token } });
  }
  return located;
}

/**
 * Asks one app for a token. The user answers in that app's window.
 * @param {{port: number}} app The app to ask.
 * @param {AbortSignal} signal Cancels the request.
 * @returns {Promise<string | null>} The token, or null when the user said no, time ran out or the app is busy.
 */
async function requestToken(app, signal) {
  try {
    const response = await bridgeFetch(app.port, "/pair", { method: "POST" }, PAIR_TIMEOUT_MS, signal);
    if (!response.ok) {
      return null;
    }
    const body = await response.json();
    return typeof body.token === "string" ? body.token : null;
  } catch (error) {
    return null;
  }
}

/**
 * Asks every app at once. The first token wins, because only the app in the
 * user's own session can be approved.
 * @param {{port: number, instance: string}[]} apps The apps to ask.
 * @param {AbortController} controller Cancels the other requests when one wins.
 * @returns {Promise<{port: number, instance: string, token: string} | null>}
 */
function firstToken(apps, controller) {
  return new Promise((resolve) => {
    let remaining = apps.length;
    for (const app of apps) {
      requestToken(app, controller.signal)
        .then((token) => {
          if (token) {
            resolve({ port: app.port, instance: app.instance, token });
          }
        })
        .finally(() => {
          remaining -= 1;
          if (remaining === 0) {
            resolve(null);
          }
        });
    }
  });
}

/**
 * Pairs with the FetchStorm apps that run now and saves the first approved pairing.
 * @returns {Promise<{port: number, instance: string, token: string} | null>} The pairing, or null when no app runs or nobody approved.
 */
function pairWithApps() {
  if (!pairingInFlight) {
    pairingInFlight = runPairing().finally(() => {
      pairingInFlight = null;
    });
  }
  return pairingInFlight;
}

/** Does the work of pairWithApps once. */
async function runPairing() {
  const apps = await scanApps();
  if (apps.length === 0) {
    return null;
  }
  // The popup reads this flag to show that the app waits for approval.
  await storageApi.set({ [WAITING_KEY]: Date.now() });
  const controller = new AbortController();
  try {
    const pairing = await firstToken(apps, controller);
    if (pairing) {
      await storageApi.set({ [PAIRING_KEY]: pairing });
    }
    return pairing;
  } finally {
    // Cancels the requests that are still open. The other apps close their dialogs.
    controller.abort();
    await storageApi.remove(WAITING_KEY);
  }
}

/**
 * Posts links to the app.
 * @param {{port: number, token: string}} pairing The app and its token.
 * @param {string[]} urls Links to add.
 * @param {string} [referrer] Page the links came from.
 * @returns {Promise<Response | null>} The reply, or null when the app does not answer.
 */
async function postAdd(pairing, urls, referrer) {
  try {
    return await bridgeFetch(pairing.port, "/add", {
      method: "POST",
      headers: { "Content-Type": "application/json", [TOKEN_HEADER]: pairing.token },
      body: JSON.stringify({ urls, referrer }),
    });
  } catch (error) {
    return null;
  }
}

/**
 * Sends links to the app.
 * @param {string[]} urls Links to add.
 * @param {string} [referrer] Page the links came from.
 * @param {boolean} [mayPair] True when the call may wait for the user to approve a new pairing.
 * @returns {Promise<boolean>} True only when the app accepted the links.
 */
async function sendToApp(urls, referrer, mayPair = false) {
  let pairing = await locateApp();
  if (!pairing && mayPair) {
    pairing = await pairWithApps();
  }
  if (!pairing) {
    return false;
  }
  let response = await postAdd(pairing, urls, referrer);
  if (response && response.status === 401) {
    // The app does not know this token any more. Pair again.
    await clearPairing();
    pairing = mayPair ? await pairWithApps() : null;
    response = pairing ? await postAdd(pairing, urls, referrer) : null;
  }
  return Boolean(response && response.ok);
}

/**
 * Tells the popup what state the connection is in. It starts a pairing when none works.
 * @returns {Promise<{state: "connected" | "waiting" | "denied" | "down", version?: string}>}
 */
async function checkConnection() {
  const located = await locateApp();
  if (located) {
    const response = await bridgeFetch(located.port, "/ping", {
      headers: { [TOKEN_HEADER]: located.token },
    }).catch(() => null);
    if (response && response.ok) {
      return { state: "connected", version: located.version };
    }
    if (response && response.status === 401) {
      await clearPairing();
    } else {
      return { state: "down" };
    }
  }
  // Wait for the answer. The popup shows the waiting text through `isWaiting`.
  const pairing = await pairWithApps();
  if (pairing) {
    const info = await hello(pairing.port);
    return { state: "connected", version: info ? info.version : "" };
  }
  return (await scanApps()).length === 0 ? { state: "down" } : { state: "denied" };
}

/**
 * Tells whether a pairing waits for the user right now.
 * @returns {Promise<boolean>}
 */
async function isWaiting() {
  const stored = await storageApi.get(WAITING_KEY);
  return Boolean(stored[WAITING_KEY]) && Date.now() - stored[WAITING_KEY] < PAIR_TIMEOUT_MS;
}
