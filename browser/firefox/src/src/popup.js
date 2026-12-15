const st = document.getElementById("st");
const pr = document.getElementById("pair");

chrome.storage.local.get(["spireToken", "spireApi"]).then(async (cfg) => {
  pr.textContent = cfg.spireToken ? "yes" : "no";
  pr.className = cfg.spireToken ? "ok" : "off";
  if (!cfg.spireToken) {
    st.textContent = "not paired";
    st.className = "off";
    return;
  }
  try {
    const resp = await fetch(`${cfg.spireApi || "http://127.0.0.1:47821"}/v1/health`, {
      headers: { Authorization: `Bearer ${cfg.spireToken}` },
    });
    st.textContent = resp.ok ? "running" : "error";
    st.className = resp.ok ? "ok" : "off";
  } catch {
    st.textContent = "unreachable";
    st.className = "off";
  }
});

document.getElementById("open").addEventListener("click", () => chrome.runtime.openOptionsPage());
