// Runs only on allowlisted hosts (manifest). Reads ONLY the visible model label and notices that
// a message was sent (Enter in the message box or a click on the site's send button); never reads
// prompts, responses, cookies or storage of the page. Token counts are not visible on these sites
// and are never guessed: each sent message is reported as one request with unknown tokens.
(async () => {
  // Started twice in one page (manifest + late start by the background script, or a reloaded
  // extension): the newest copy takes over and older copies go quiet.
  const me = Symbol("geeknet-cashier-monitor");
  globalThis.__geeknetCashierMonitor = me;
  const active = () => globalThis.__geeknetCashierMonitor === me;
  const tell = (m) => { try { if (active()) chrome.runtime.sendMessage(m); } catch { /* extension was reloaded: this copy is dead */ } };
  const { SITES, SEND_FALLBACK } = await import(chrome.runtime.getURL("src/sites.js"));
  const host = location.hostname.replace(/^www\./, "");
  const site = SITES[host];
  if (!site) return;
  const stored = await chrome.storage.local.get("selectorOverrides");
  const sel = { ...site, ...((stored.selectorOverrides || {})[host] || {}) };

  const first = (list) => {
    for (const s of list) {
      try {
        const el = document.querySelector(s);
        if (el) return el;
      } catch { /* invalid selector => treated as missing */ }
    }
    return null;
  };

  let last = "";
  const report = () => {
    const el = first(sel.model);
    const label = el ? (el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 80) : null;
    const health = el ? "ok" : "selector_missing";
    const key = `${label}|${health}`;
    if (key === last) return;
    last = key;
    tell({ type: "observation", host, provider: site.provider, model_displayed: label, health });
  };

  let t;
  new MutationObserver(() => { clearTimeout(t); t = setTimeout(report, 1500); }).observe(document.body, { childList: true, subtree: true });
  setTimeout(report, 2000);

  // A message was sent: Enter (no Shift) in an editable message box, or a click on a send button.
  let lastSent = 0;
  const sent = (how) => {
    const now = Date.now();
    if (now - lastSent < 1500) return; // Enter + button click of the same send count once
    lastSent = now;
    const el = first(sel.model);
    const label = el ? (el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 80) : null;
    tell({ type: "message_sent", host, provider: site.provider, model_displayed: label, how });
  };
  const isComposer = (t) => t && (t.tagName === "TEXTAREA" || t.isContentEditable);
  const hasText = (t) => ((t.tagName === "TEXTAREA" ? t.value : t.textContent) || "").trim().length > 0;
  document.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && isComposer(e.target) && hasText(e.target)) sent("enter");
  }, true);
  // A send button counts only when a message box near it holds text: cookie banners, empty boxes and
  // other forms on the page are not messages.
  const composerNear = (b) => {
    let n = b.parentElement;
    for (let i = 0; n && n !== document.body && i < 8; i++, n = n.parentElement) {
      const boxes = n.querySelectorAll("textarea, [contenteditable='true']");
      if (boxes.length) return [...boxes].some(hasText);
    }
    return false;
  };
  const sendSel = [...(sel.send || []), ...SEND_FALLBACK].join(",");
  document.addEventListener("click", (e) => {
    let b = null;
    try { b = e.target instanceof Element ? e.target.closest(sendSel) : null; } catch { b = null; }
    if (b && !b.disabled && b.getAttribute("aria-disabled") !== "true" && composerNear(b)) sent("button");
  }, true);

  // Stop: only clicks the site's own Stop button in THIS tab, and reports whether it existed.
  // Clicking Stop does not prove the provider stopped computing or billing.
  chrome.runtime.onMessage.addListener((msg, _s, reply) => {
    if (msg?.type !== "stop_generation" || !active()) return;
    const b = first(sel.stop);
    if (b) { b.click(); reply({ ok: true, note: "clicked_site_stop" }); } else reply({ ok: false, note: "no_stop_button" });
  });
})();
