// Runs only on allowlisted hosts (manifest). Reads ONLY the visible model label, the tab's title
// (the site puts the conversation's name there) and the conversation id in the address, and notices
// that a message was sent (Enter in the message box or a click on the site's send button); never
// reads prompts, responses, cookies or storage of the page. On grok.com's own "Usage & Billing" page it also
// reads the plan card's visible numbers only (plan name, "N% used", "Resets <date> (UTC)"), nothing else; on claude.ai's "Settings > Usage"
// the numbers of "This week" and "Claude Duet credit" only (percent, dollars, reset times). Token counts are not visible on these sites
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

  // claude.ai "Settings > Usage": Duet's own meter. The plan's week goes along so that the app can tell which account it is.
  const claudeUsage = (now) => {
    const DAYS = ["sun", "mon", "tue", "wed", "thu", "fri", "sat"];
    const words = (el) => { // text pieces apart: glued together, "day 6 of 7" + "36%" would read 736%
      const w = document.createTreeWalker(el, NodeFilter.SHOW_TEXT), out = [];
      while (w.nextNode()) out.push(w.currentNode.data);
      return out.join(" ").replace(/\s+/g, " ").trim();
    };
    // the smallest block around a label in which `has` is found
    const block = (label, has) => {
      for (const el of document.querySelectorAll("button,span,div,p,h2,h3,h4")) {
        if ((el.textContent || "").trim() !== label) continue; // an icon inside has no text
        for (let e = el, i = 0; e && e !== document.body && i < 8; e = e.parentElement, i++) if (has.test(words(e))) return e;
      }
      return null;
    };
    // "Resets Saturday 12:00 PM" / "Resets 3:20 PM", in this computer's time → the next such moment
    const resets = (text) => {
      const m = text.match(/Resets\s+(?:([A-Za-z]{3})[a-z]*\s+)?(?:at\s+)?(\d{1,2}):(\d{2})\s*([AP])\.?M/i);
      const day = m?.[1] ? DAYS.indexOf(m[1].toLowerCase()) : null;
      if (!m || day === -1) return null;
      const d = new Date(now);
      d.setHours((Number(m[2]) % 12) + (/p/i.test(m[4]) ? 12 : 0), Number(m[3]), 0, 0);
      if (day != null) d.setDate(d.getDate() + ((day - d.getDay() + 7) % 7));
      if (d <= now) d.setDate(d.getDate() + (day != null ? 7 : 1));
      return d.toISOString();
    };
    const meter = (text) => {
      const m = text.match(/\$\s*([\d,]+(?:\.\d+)?)\s*\/\s*\$\s*([\d,]+(?:\.\d+)?)\s*(?:USD\s*)?used/i);
      const n = (s) => Number(s.replace(/,/g, ""));
      return m && { used_usd: n(m[1]), limit_usd: n(m[2]), resets_at: resets(text.slice(0, m.index)) };
    };
    const week = block("This week", /Resets.*\d\s*%/i);
    const small = block("Claude Duet credit", /\$[^$]+\/\s*\$[^$]+used/i);
    if (!week || !small) return null;
    const w = words(week), texts = words(small.closest("[role=group],fieldset") || small);
    const pct = [...w.matchAll(/(\d{1,3})\s*%/g)].pop(), at = resets(w);
    const [main, day] = texts.split(/24-hour limit/i);
    const duet = meter(main);
    if (!pct || !at || !duet) return null;
    return { texts: `${w}|${texts}`, usage: { week_percentage: Number(pct[1]), week_resets_at: at, duet, duet_day: day ? meter(day) : null } };
  };
  // The words on the page decide what is new: "Saturday 12:00 PM" on a page left open past that time is an old reading, not next week's.
  let seen = { texts: "", at: 0, usage: null };
  const reportClaude = () => {
    if (host !== "claude.ai" || !/settings\/usage/.test(location.pathname + location.hash)) return;
    const r = claudeUsage(new Date());
    if (!r || r.texts === seen.texts) return;
    const mine = (seen = { texts: r.texts, at: Date.now(), usage: r.usage });
    const push = () => {
      if (!active() || seen !== mine || Date.now() - mine.at > 600_000) return;
      try { chrome.runtime.sendMessage({ type: "claude_usage", host, usage: mine.usage }, (a) => { void chrome.runtime.lastError; if (!a?.ok) setTimeout(push, 60_000); }); } catch { /* extension was reloaded */ }
    };
    push(); // again each minute for ten minutes while the app is closed
  };

  let last = "";
  const report = () => {
    reportConversation();
    reportPlan();
    reportClaude();
    const el = first(sel.model);
    const label = el ? (el.textContent || "").trim().replace(/\s+/g, " ").slice(0, 80) : null;
    const health = el ? "ok" : "selector_missing";
    const key = `${label}|${health}`;
    if (key === last) return;
    last = key;
    tell({ type: "observation", host, provider: site.provider, model_displayed: label, health });
  };

  let t;
  new MutationObserver(() => { clearTimeout(t); t = setTimeout(report, 1500); }).observe(document.body, { childList: true, subtree: true, characterData: host === "claude.ai" });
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
