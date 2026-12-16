// Spire browser extension — background service worker (Chromium MV3).
// Detects navigations to domains blocked by the local Spire service and
// redirects them to the branded "Spire Protected You" page.

const API_BASE = "http://127.0.0.1:47821";
const CHECK_TTL_MS = 30000;

async function getConfig() {
  const { spireToken, spireApi } = await chrome.storage.local.get(["spireToken", "spireApi"]);
  return {
    token: spireToken || null,
    api: spireApi || API_BASE,
  };
}

async function apiFetch(path, opts = {}) {
  const { token, api } = await getConfig();
  if (!token) return null;
  try {
    const resp = await fetch(`${api}${path}`, {
      ...opts,
      headers: {
        "Content-Type": "application/json",
        Authorization: `Bearer ${token}`,
        ...(opts.headers || {}),
      },
    });
    if (!resp.ok) return null;
    return resp.json();
  } catch {
    // Service unavailable — fail safe (do not block navigation).
    return null;
  }
}

const checkCache = new Map(); // host -> {blocked, expires}

async function isBlocked(host) {
  const now = Date.now();
  const cached = checkCache.get(host);
  if (cached && cached.expires > now) return cached.blocked;
  const res = await apiFetch(`/v1/check?host=${encodeURIComponent(host)}`);
  const blocked = !!(res && res.blocked);
  // Only cache "allowed" verdicts. Blocked verdicts are always re-fetched so
  // a bypass/allow rule created seconds ago takes effect on the very next
  // navigation — no reliance on cache-invalidation messages reaching us.
  if (!blocked) {
    checkCache.set(host, { blocked, expires: now + CHECK_TTL_MS });
    if (checkCache.size > 5000) checkCache.clear();
  }
  return blocked;
}

async function handleNavigation(tabId, url) {
  let u;
  try {
    u = new URL(url);
  } catch {
    return;
  }
  if (u.protocol !== "http:" && u.protocol !== "https:") return;
  if (u.hostname === "127.0.0.1" || u.hostname === "localhost") return;

  const host = u.hostname;
  if (!(await isBlocked(host))) return;

  // Don't redirect our own block page.
  if (u.protocol === "chrome-extension:" || url.includes("blocked.html")) return;

  const target = chrome.runtime.getURL("src/blocked.html") +
    `?host=${encodeURIComponent(host)}` +
    `&url=${encodeURIComponent(url)}`;
  chrome.tabs.update(tabId, { url: target });
}

chrome.webNavigation.onBeforeNavigate.addListener((details) => {
  if (details.frameId !== 0) return;
  handleNavigation(details.tabId, details.url);
});

// The blocked page messages us after creating a bypass or allow rule so we
// can drop the stale cached "blocked" verdict for that host immediately
// (otherwise the continue/bypass navigation would be redirected right back).
chrome.runtime.onMessage.addListener((msg) => {
  if (msg && msg.type === "spire-invalidate" && typeof msg.host === "string") {
    checkCache.delete(msg.host);
  }
});

// Re-check periodically so cache stays fresh and pairing changes apply.
chrome.alarms.create("spire-refresh", { periodInMinutes: 1 });
chrome.alarms.onAlarm.addListener(() => checkCache.clear());

chrome.runtime.onInstalled.addListener(() => {
  chrome.runtime.openOptionsPage();
});
