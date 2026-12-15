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

// Deliberate unsafe continue: just navigate to the original URL.
document.getElementById("continue").addEventListener("click", () => {
  chrome.tabs.update({ url: originalUrl });
});

// Temporary bypass: tell Spire to allow this domain for 5 minutes, then continue.
document.getElementById("bypass5").addEventListener("click", async () => {
  try {
    await api("/v1/bypasses", {
      method: "POST",
      body: JSON.stringify({ domain: host, ttl_secs: 300 }),
    });
    chrome.tabs.update({ url: originalUrl });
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
    chrome.tabs.update({ url: originalUrl });
  } catch (e) {
    showErr(e);
  }
});
