// Runs only on allowlisted hosts (manifest). Reads ONLY the visible model label, the tab's title
// (the site puts the conversation's name there) and the conversation id in the address, and notices
// that a message was sent (Enter in the message box or a click on the site's send button); never
// reads prompts, responses, cookies or storage of the page. On grok.com's own "Usage & Billing" page it also
// reads the plan card's visible numbers only (plan name, "N% used", "Resets <date> (UTC)"), nothing else. Token counts are not visible on these sites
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

  // Conversation id from the address (chatgpt.com/c/<id>, claude.ai/chat/<id>, grok.com/c/<id>,
  // gemini.google.com/app/<id>).
  const conversation = () => {
    const m = location.pathname.match(/\/(?:c|chat|app)\/([A-Za-z0-9-]{8,64})(?:[/?#]|$)/);
    return m ? m[1] : null;
  };
  // Tab title without the site's own suffix; the bare site name means "no name yet".
  const GENERIC = /^(chatgpt|claude|grok|gemini|google gemini|new chat|שיחה חדשה)$/i;
  const tabTitle = () => {
    const t = (document.title || "").replace(/\s+[-|–]\s+(ChatGPT|Claude|Grok|Gemini)\s*$/i, "").replace(/\s+/g, " ").trim().slice(0, 120);
    return t && !GENERIC.test(t) ? t : null;
  };
  const brands = (navigator.userAgentData?.brands || []).map((b) => b.brand);
  const browser = brands.includes("Microsoft Edge") ? "Edge" : brands.includes("Google Chrome") ? "Chrome" : brands.includes("Brave") ? "Brave" : "Chromium";
  let lastConv = "";
  const reportConversation = () => {
    const id = conversation();
    const title = tabTitle();
    if (!id) return;
    const key = `${id}|${title}`;
    if (key === lastConv) return;
    lastConv = key;
    tell({ type: "conversation", host, provider: site.provider, conversation_id: id, title, browser });
  };
  new MutationObserver(() => setTimeout(reportConversation, 500)).observe(document.querySelector("title") || document.head, { childList: true, subtree: true, characterData: true });

  // grok.com "Usage & Billing": the weekly included usage the site shows to the signed-in owner.
  // Only three matched values leave the page; the card's other text (card, address, e-mail) is never sent.
  const MONTHS = { jan: 1, feb: 2, mar: 3, apr: 4, may: 5, jun: 6, jul: 7, aug: 8, sep: 9, oct: 10, nov: 11, dec: 12 };
  let lastPlan = "";
  const reportPlan = () => {
    if (host !== "grok.com" || !/usage|billing|dashboard/i.test(location.pathname + document.title)) return;
    const label = [...document.querySelectorAll("div,span,p")].find((e) => e.childElementCount === 0 && /^weekly included usage$/i.test((e.textContent || "").trim()));
    let card = label;
    for (let i = 0; card && i < 6 && !/%\s*used/i.test(card.textContent || ""); i++) card = card.parentElement;
    if (!card) return;
    const text = (card.textContent || "").replace(/\s+/g, " ");
    const pct = text.match(/(\d{1,3}(?:\.\d+)?)\s*%\s*used/i);
    const rs = text.match(/Resets\s+(\d{1,2})\s+([A-Za-z]{3})[a-z]*\s+(\d{4})/i);
    const plan = text.match(/^\s*(Free|Basic|Plus|Premium\+?|Pro|Heavy|SuperGrok(?: Heavy)?|Business|Team|Enterprise)\b/i);
    if (!pct) return;
    const mon = rs && MONTHS[rs[2].toLowerCase()];
    const resets = mon ? `${rs[3]}-${String(mon).padStart(2, "0")}-${rs[1].padStart(2, "0")}` : null;
    const key = `${pct[1]}|${resets}|${plan?.[1]}`;
    if (key === lastPlan) return;
    lastPlan = key;
    tell({ type: "plan_usage", host, used_percent: Number(pct[1]), resets_on: resets, plan: plan ? plan[1] : null });
  };

  let last = "";
  const report = () => {
    reportConversation();
    reportPlan();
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
    // a new chat gets its address only after the first message: read it a moment later
    setTimeout(() => {
      tell({ type: "message_sent", host, provider: site.provider, model_displayed: label, how, conversation_id: conversation(), title: tabTitle(), browser });
      reportConversation();
    }, 4000);
  };
  const isComposer = (t) => t && (t.tagName === "TEXTAREA" || t.isContentEditable);
  const hasText = (t) => ((t.tagName === "TEXTAREA" ? t.value : t.textContent) || "").trim().length > 0;
  document.addEventListener("keydown", (e) => {
    if (e.key === "Enter" && !e.shiftKey && !e.isComposing && isComposer(e.target) && hasText(e.target)) sent("enter");
  }, true);
  const sendSel = [...(sel.send || []), ...SEND_FALLBACK].join(",");
  document.addEventListener("click", (e) => {
    let b = null;
    try { b = e.target instanceof Element ? e.target.closest(sendSel) : null; } catch { b = null; }
    if (b && !b.disabled && b.getAttribute("aria-disabled") !== "true") sent("button");
  }, true);

  // Stop: only clicks the site's own Stop button in THIS tab, and reports whether it existed.
  // Clicking Stop does not prove the provider stopped computing or billing.
  chrome.runtime.onMessage.addListener((msg, _s, reply) => {
    if (msg?.type !== "stop_generation" || !active()) return;
    const b = first(sel.stop);
    if (b) { b.click(); reply({ ok: true, note: "clicked_site_stop" }); } else reply({ ok: false, note: "no_stop_button" });
  });
})();
