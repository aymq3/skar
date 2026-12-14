// Skar asks for the tab list when its palette opens and tells us which tab to show.
// Nothing leaves this computer: Skar listens on 127.0.0.1 only.
const BASE = "http://127.0.0.1:47632";
const HEADERS = { "X-Skar-Tabs": "1" };
let polling = false;

const sleep = (ms) => new Promise((resolve) => setTimeout(resolve, ms));

async function browserId() {
  // Reading storage on every poll also keeps the service worker awake while Skar runs.
  const { browserId } = await chrome.storage.local.get("browserId");
  if (browserId) return browserId;
  const id = crypto.randomUUID();
  await chrome.storage.local.set({ browserId: id });
  return id;
}

async function sendTabs(id) {
  const tabs = (await chrome.tabs.query({})).map((t) => ({
    id: t.id,
    windowId: t.windowId,
    title: t.title || t.url || "",
    url: t.url || "",
    active: t.active,
  }));
  await fetch(`${BASE}/tabs?browser=${id}`, {
    method: "POST",
    headers: { ...HEADERS, "Content-Type": "application/json" },
    body: JSON.stringify(tabs),
  });
}

async function run(command, id) {
  if (command.type === "refresh") {
    await sendTabs(id);
  } else if (command.type === "select") {
    await chrome.tabs.update(command.tabId, { active: true });
    await chrome.windows.update(command.windowId, { focused: true });
  }
}

async function poll() {
  if (polling) return;
  polling = true;
  try {
    for (;;) {
      const id = await browserId();
      let response;
      try {
        response = await fetch(`${BASE}/tabs/next?browser=${id}`, { headers: HEADERS });
      } catch {
        // Skar is not running. The alarm below tries again later.
        return;
      }
      if (response.status === 200) {
        await response.json().then((command) => run(command, id)).catch(() => {});
      } else if (response.status !== 204) {
        return;
      }
    }
  } finally {
    polling = false;
  }
}

chrome.alarms.create("skar-tabs", { periodInMinutes: 0.5 });
chrome.alarms.onAlarm.addListener(poll);
chrome.runtime.onStartup.addListener(poll);
chrome.runtime.onInstalled.addListener(poll);
poll();
