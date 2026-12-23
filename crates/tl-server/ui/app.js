(async function init() {
  const statusEl = document.getElementById("server-status");
  if (!statusEl) return;

  try {
    const resp = await fetch("/health");
    if (!resp.ok) throw new Error(`HTTP ${resp.status}`);
    const data = await resp.json();
    statusEl.textContent = `Connected (v${data.version})`;
    statusEl.classList.add("ok");
  } catch (err) {
    statusEl.textContent = `Disconnected (${err.message})`;
    statusEl.classList.add("err");
  }
})();
