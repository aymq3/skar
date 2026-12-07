const BRIDGE_URL = "http://127.0.0.1:47629/downloads";
const prevSample = new Map();

async function syncDownloads() {
  try {
    const list = await chrome.downloads.search({ state: "in_progress" });
    const now = Date.now();
    const payload = list.map((d) => {
      const prev = prevSample.get(d.id);
      let speed_bps = 0;
      if (prev && now > prev.t && d.bytesReceived >= prev.b) {
        speed_bps = Math.round(((d.bytesReceived - prev.b) * 1000) / (now - prev.t));
      }
      prevSample.set(d.id, { b: d.bytesReceived, t: now });
      return {
        id: d.id,
        filename: d.filename || d.url || "Download",
        browser: "Browser",
        bytes_received: d.bytesReceived || 0,
        total_bytes: d.totalBytes > 0 ? d.totalBytes : null,
        paused: Boolean(d.paused),
        speed_bps,
      };
    });

    const resp = await fetch(BRIDGE_URL, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify(payload),
    });
    if (!resp.ok) return;
    const cmds = await resp.json();
    for (const cmd of cmds) {
      if (cmd.action === "pause") await chrome.downloads.pause(cmd.id);
      else if (cmd.action === "resume") await chrome.downloads.resume(cmd.id);
      else if (cmd.action === "cancel") await chrome.downloads.cancel(cmd.id);
    }
  } catch (_) {}
}

setInterval(syncDownloads, 1000);
chrome.downloads.onCreated.addListener(syncDownloads);
chrome.downloads.onChanged.addListener(syncDownloads);
