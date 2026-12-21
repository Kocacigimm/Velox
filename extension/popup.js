const BRIDGE = "http://127.0.0.1:41920";
const statusEl = document.getElementById("status");
const autoEl = document.getElementById("autoCapture");
const urlEl = document.getElementById("manualUrl");
const sendBtn = document.getElementById("sendBtn");
const msgEl = document.getElementById("msg");

async function checkStatus() {
  let isOnline = false;
  try {
    isOnline = (await fetch(`${BRIDGE}/api/health`)).ok;
  } catch {}
  statusEl.textContent = isOnline ? "Bağlı" : "Velox Kapalı";
  statusEl.className = `badge ${isOnline ? "online" : "offline"}`;
  sendBtn.disabled = !isOnline;
}

// Cookies of the page the URL belongs to, as a Cookie header value.
function cookiesFor(url) {
  return new Promise((resolve) => {
    try {
      chrome.cookies.getAll({ url }, (cookies) => {
        resolve((cookies || []).map((c) => `${c.name}=${c.value}`).join("; "));
      });
    } catch {
      resolve("");
    }
  });
}

chrome.storage.local.get({ autoCapture: true }, (data) => {
  autoEl.checked = Boolean(data.autoCapture);
});
autoEl.addEventListener("change", () => {
  chrome.storage.local.set({ autoCapture: autoEl.checked });
});
sendBtn.addEventListener("click", async () => {
  const url = urlEl.value.trim();
  if (!url) return;
  msgEl.textContent = "Gönderiliyor...";
  try {
    const cookie = await cookiesFor(url);
    const res = await fetch(`${BRIDGE}/api/add`, {
      method: "POST",
      headers: { "Content-Type": "application/json" },
      body: JSON.stringify({
        url,
        customHeaders: cookie ? { Cookie: cookie } : undefined,
      }),
    });
    msgEl.textContent = res.ok ? "Velox'a eklendi!" : "Hata: geçersiz bağlantı.";
    if (res.ok) urlEl.value = "";
  } catch {
    msgEl.textContent = "Velox'a ulaşılamadı.";
  }
});
checkStatus();