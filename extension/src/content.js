// Runs only on allowlisted hosts (manifest). Reads ONLY the visible model label; never reads
// prompts, responses, cookies or storage of the page.
(async () => {
  const { SITES } = await import(chrome.runtime.getURL("src/sites.js"));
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
    chrome.runtime.sendMessage({ type: "observation", host, provider: site.provider, model_displayed: label, health });
  };

  let t;
  new MutationObserver(() => { clearTimeout(t); t = setTimeout(report, 1500); }).observe(document.body, { childList: true, subtree: true });
  setTimeout(report, 2000);

  // Stop: only clicks the site's own Stop button in THIS tab, and reports whether it existed.
  // Clicking Stop does not prove the provider stopped computing or billing.
  chrome.runtime.onMessage.addListener((msg, _s, reply) => {
    if (msg?.type !== "stop_generation") return;
    const b = first(sel.stop);
    if (b) { b.click(); reply({ ok: true, note: "clicked_site_stop" }); } else reply({ ok: false, note: "no_stop_button" });
  });
})();
