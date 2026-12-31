// Forwards minimal observations to the local app via Chrome Native Messaging.
// No network calls, no secrets in the bundle: the native host authenticates to the collector.
const HOST = "net.geeknet.cashier";
const health = {};

function send(obs) {
  return new Promise((resolve) => {
    try {
      chrome.runtime.sendNativeMessage(HOST, obs, (resp) => {
        const err = chrome.runtime.lastError?.message;
        resolve(err ? { ok: false, error: err } : resp);
      });
    } catch (e) {
      resolve({ ok: false, error: String(e) });
    }
  });
}

chrome.runtime.onMessage.addListener((msg, sender, reply) => {
  if (msg?.type === "observation" && sender.tab) {
    const page = `${sender.tab.id}:${sender.documentId || ""}`;
    health[msg.host] = { health: msg.health, at: new Date().toISOString() };
    send({
      kind: "browser_observation",
      host: msg.host,
      provider: msg.provider,
      model_displayed: msg.model_displayed,
      health: msg.health,
      page,
      at: new Date().toISOString(),
    }).then((r) => { health[msg.host].native = r?.ok ? "ok" : (r?.error || "error"); });
    return false;
  }
  if (msg?.type === "message_sent" && sender.tab) {
    health[msg.host] = { ...(health[msg.host] || {}), sent_at: new Date().toISOString() };
    send({
      kind: "browser_message",
      id: crypto.randomUUID(),
      host: msg.host,
      provider: msg.provider,
      model_displayed: msg.model_displayed,
      conversation_id: msg.conversation_id || null,
      title: msg.title || null,
      browser: msg.browser || null,
      at: new Date().toISOString(),
    }).then((r) => { health[msg.host].native = r?.ok ? "ok" : (r?.error || "error"); });
    return false;
  }
  if (msg?.type === "conversation" && sender.tab) {
    send({
      kind: "browser_conversation",
      host: msg.host,
      conversation_id: msg.conversation_id,
      title: msg.title || null,
      browser: msg.browser || null,
    });
    return false;
  }
  if (msg?.type === "plan_usage" && sender.tab) {
    send({ kind: "browser_plan_usage", host: msg.host, used_percent: msg.used_percent, resets_on: msg.resets_on || null, plan: msg.plan || null });
    return false;
  }
  if (msg?.type === "claude_usage" && sender.tab) {
    send({ kind: "browser_claude_usage", host: msg.host, usage: msg.usage }).then((r) => reply({ ok: r?.ok === true }));
    return true; // the answer comes later
  }
  if (msg?.type === "health") { reply(health); return false; }
  return false;
});

// Chrome does not put manifest content scripts into tabs that were already open when the
// extension was loaded or updated. Start the counter there too (only on the approved sites the
// manifest lists; the page script ignores a second start).
async function attachToOpenTabs() {
  const matches = chrome.runtime.getManifest().content_scripts[0].matches;
  let tabs = [];
  try { tabs = await chrome.tabs.query({ url: matches }); } catch { return; }
  for (const tab of tabs) {
    if (tab.id == null) continue;
    chrome.scripting.executeScript({ target: { tabId: tab.id }, files: ["src/content.js"] }).catch(() => {});
  }
}
chrome.runtime.onInstalled.addListener(attachToOpenTabs);
