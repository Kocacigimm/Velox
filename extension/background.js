const BRIDGE = "http://127.0.0.1:41920";
const NATIVE_HOST = "com.velox.downloadmanager";

function storageGet(defaults) {
  return new Promise((resolve) => chrome.storage.local.get(defaults, resolve));
}

function storageSet(value) {
  return new Promise((resolve) => chrome.storage.local.set(value, resolve));
}

// Talks to the native messaging host when it is installed; the browser
// launches it and we exchange length-prefixed JSON over stdio.
function sendNative(payload) {
  return new Promise((resolve, reject) => {
    try {
      chrome.runtime.sendNativeMessage(NATIVE_HOST, payload, (response) => {
        const err = chrome.runtime.lastError;
        if (err || !response) reject(err || new Error("native host yanıt vermedi"));
        else resolve(response);
      });
    } catch (e) {
      reject(e);
    }
  });
}

async function isBridgeOnline() {
  try {
    const controller = new AbortController();
    const t = setTimeout(() => controller.abort(), 900);
    const res = await fetch(`${BRIDGE}/api/health`, { signal: controller.signal });
    clearTimeout(t);
    return res.ok;
  } catch {
    return false;
  }
}

async function isAppOnline() {
  try {
    const res = await sendNative({ type: "ping" });
    return Boolean(res.online);
  } catch {
    return isBridgeOnline();
  }
}

async function sendToVelox(url, fileName) {
  try {
    const res = await sendNative({ type: "add", url, fileName: fileName || undefined });
    if (res.ok) return true;
  } catch {
    // Native host not installed - fall back to the local HTTP bridge.
  }
  try {
    const res = await fetch(`${BRIDGE}/api/add`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({ url, fileName: fileName || undefined }),
    });
    return res.ok;
  } catch {
    return false;
  }
}

chrome.runtime.onInstalled.addListener(async () => {
  const data = await storageGet({ autoCapture: true });
  await storageSet({ autoCapture: data.autoCapture });
  chrome.contextMenus.create({
    id: "velox-download-link",
    title: "Velox ile İndir",
    contexts: ["link", "video", "audio", "image"],
  });
});

chrome.contextMenus.onClicked.addListener(async (info) => {
  const url = info.linkUrl || info.srcUrl;
  if (!url || !/^https?:\/\//i.test(url)) return;
  if (!(await isAppOnline())) return;
  await sendToVelox(url);
});

chrome.downloads.onCreated.addListener(async (item) => {
  const url = item.finalUrl || item.url;
  if (!url || !/^https?:\/\//i.test(url)) return;
  const { autoCapture } = await storageGet({ autoCapture: true });
  if (!autoCapture || !(await isAppOnline())) return;
  if (await sendToVelox(url, item.filename || undefined)) {
    chrome.downloads.cancel(item.id, () => chrome.downloads.erase({ id: item.id }));
  }
});
