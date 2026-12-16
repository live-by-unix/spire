// Spire blocked-page logic. Runs on the extension's blocked.html page.

const params = new URLSearchParams(location.search);
const host = params.get("host") || "";
const originalUrl = params.get("url") || `https://${host}/`;

const API_BASE = "http://127.0.0.1:47821";

async function getConfig() {
  const { spireToken, spireApi } = await chrome.storage.local.get(["spireToken", "spireApi"]);
  return { token: spireToken || null, api: spireApi || API_BASE };
}

async function api(path, opts = {}) {
  const { token, api } = await getConfig();
  if (!token) throw new Error("Spire extension is not paired. Open the extension options to connect.");
  const resp = await fetch(`${api}${path}`, {
    ...opts,
    headers: {
      "Content-Type": "application/json",
      Authorization: `Bearer ${token}`,
      ...(opts.headers || {}),
    },
  });
  if (!resp.ok) throw new Error(`Spire API error ${resp.status}`);
  const ct = resp.headers.get("content-type") || "";
  return ct.includes("json") ? resp.json() : resp.text();
}

document.getElementById("domain").textContent = host;

api(`/v1/blockinfo?host=${encodeURIComponent(host)}`)
  .then((info) => {
    document.getElementById("d-domain").textContent = info.domain || host;
    document.getElementById("d-rule").textContent = info.rule_value ? `${info.rule_kind || ""} ${info.rule_value}`.trim() : "—";
    document.getElementById("d-list").textContent = info.list_name || "Manual rule";
    document.getElementById("d-time").textContent = info.timestamp ? new Date(info.timestamp).toLocaleString() : "—";
    document.getElementById("d-reason").textContent = info.reason || "Blocked by Spire";
  })
  .catch((e) => {
    document.getElementById("d-reason").textContent = `Could not load block details: ${e.message}`;
  });

function showErr(e) {
  document.getElementById("err").textContent = String(e.message || e);
}

// Drop the extension's cached "blocked" verdict, then navigate. Without the
// invalidation the service worker would redirect this navigation straight
// back to the block page. We navigate via location.href rather than
// chrome.tabs.update because tabs.update requires a tabId in Firefox and
// is unreliable from extension pages; a normal navigation fires
// webNavigation.onBeforeNavigate exactly like a typed URL would.
async function go() {
  try {
    const rt = typeof browser !== "undefined" ? browser : chrome;
    await rt.runtime.sendMessage({ type: "spire-invalidate", host });
  } catch { /* background worker may be asleep; navigation still proceeds */ }
  location.href = originalUrl;
}

// Deliberate unsafe continue. DNS still blocks the domain, so create a
// one-hour bypass first — otherwise the site could never load.
document.getElementById("continue").addEventListener("click", async () => {
  try {
    await api("/v1/bypasses", {
      method: "POST",
      body: JSON.stringify({ domain: host, ttl_secs: 3600 }),
    });
    await go();
  } catch (e) {
    showErr(e);
  }
});

// Temporary bypass: tell Spire to allow this domain for 5 minutes, then continue.
document.getElementById("bypass5").addEventListener("click", async () => {
  try {
    await api("/v1/bypasses", {
      method: "POST",
      body: JSON.stringify({ domain: host, ttl_secs: 300 }),
    });
    await go();
  } catch (e) {
    showErr(e);
  }
});

// Persistent allow: create an Allow rule, then continue.
document.getElementById("allowlist").addEventListener("click", async () => {
  try {
    await api("/v1/rules", {
      method: "POST",
      body: JSON.stringify({ type: "domain", value: host, action: "allow" }),
    });
    await go();
  } catch (e) {
    showErr(e);
  }
});
