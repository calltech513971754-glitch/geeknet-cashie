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
      at: new Date().toISOString(),
    }).then((r) => { health[msg.host].native = r?.ok ? "ok" : (r?.error || "error"); });
    return false;
  }
  if (msg?.type === "health") { reply(health); return false; }
  return false;
});
