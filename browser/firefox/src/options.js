const apiInput = document.getElementById("api");
const codeInput = document.getElementById("code");
const statusEl = document.getElementById("status");

chrome.storage.local.get(["spireToken", "spireApi"]).then((cfg) => {
  if (cfg.spireApi) apiInput.value = cfg.spireApi;
  if (cfg.spireToken) statusEl.innerHTML = '<span class="ok">Paired. Token stored locally.</span>';
});

document.getElementById("pair").addEventListener("click", async () => {
  statusEl.textContent = "";
  const api = apiInput.value.trim().replace(/\/$/, "");
  const code = codeInput.value.trim();
  if (!code) {
    statusEl.innerHTML = '<span class="err">Enter the pairing code from Spire.</span>';
    return;
  }
  try {
    const resp = await fetch(`${api}/v1/pair`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ code }),
    });
    if (!resp.ok) throw new Error(`Pairing failed (${resp.status})`);
    const { token } = await resp.json();
    await chrome.storage.local.set({ spireToken: token, spireApi: api });
    statusEl.innerHTML = '<span class="ok">Paired successfully.</span>';
  } catch (e) {
    statusEl.innerHTML = `<span class="err">${e.message || e}. Is the Spire service running?</span>`;
  }
});
