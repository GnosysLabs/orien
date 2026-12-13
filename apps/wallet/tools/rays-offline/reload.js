// Installed before the wallet scripts so the next save can recover a JS error.
(() => {
  const key = "offline-reload-view";
  const el = id => document.getElementById(id);
  const status = (text, detail = "Watching apps/wallet/ui") => {
    const badge = el("hot-status");
    if (badge) {
      badge.textContent = "OFFLINE · " + text;
      badge.title = detail;
    }
  };
  function remember() {
    const chatOpen = el("chat") && !el("chat").hidden;
    const scroll = el(chatOpen ? "ch-log" : "community");
    if (!scroll || sessionStorage.getItem(key)) return;
    sessionStorage.setItem(key, JSON.stringify({
      chatOpen, scroll: scroll.scrollTop, feed: el("cm-body")?.value,
      message: el("ch-text")?.value, focus: document.activeElement?.id
    }));
  }
  window.restoreOfflineView = async () => {
    const saved = JSON.parse(sessionStorage.getItem(key) || "null");
    if (!saved) return;
    if (saved.chatOpen) await openRoom("community");
    for (const [id,text] of [["cm-body",saved.feed],["ch-text",saved.message]]) {
      if (!text) continue;
      const field = el(id);
      field.value = text;
      field.dispatchEvent(new Event("input", {bubbles:true}));
      if (saved.focus === id) field.focus({preventScroll:true});
    }
    el(saved.chatOpen ? "ch-log" : "community").scrollTop = saved.scroll;
    sessionStorage.removeItem(key);
  };
  async function check() {
    try {
      const change = await window.__TAURI__.core.invoke("ui_change");
      if (change?.reload) {
        remember();
        location.reload();
        return;
      }
      if (change?.css !== undefined) {
        document.head.querySelector("style").textContent = change.css;
        status("UPDATED");
      } else if (el("hot-status")?.textContent !== "OFFLINE · HOT") {
        status("HOT");
      }
    } catch (e) {
      status("PAUSED",String(e));
    }
    setTimeout(check, 350);
  }
  window.addEventListener("DOMContentLoaded", () => setTimeout(check, 350), {once:true});
})();
