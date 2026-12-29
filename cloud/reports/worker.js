// Inbox for fault reports of GeekNet_Cashier. Anyone can leave a report; nobody can read one through this address.
// Reports are read only inside the owner's Cloudflare account (KV "REPORTS"). No address or identity of the sender is kept.
// A picture is too big for the account's own tools, so whoever is inside the account can write a pass there
// (key "pass:<64 random hex digits>", value: the report's number, gone after minutes) and collect that one picture once.
const MAX_BODY = 4 * 1024 * 1024;
const MAX_IMAGE = 2.5 * 1024 * 1024;
const PER_DAY = 100;
const KEEP = 180 * 86400; // seconds

const json = (status, body) => new Response(JSON.stringify(body), { status, headers: { "content-type": "application/json; charset=utf-8", "cache-control": "no-store", "x-content-type-options": "nosniff" } });
const text = (v, max) => (typeof v === "string" && v.trim() ? v.trim().slice(0, max) : null);

/** Is it a base64 PNG / JPEG of a fair size? Only the start is decoded (a full decode costs too much time here);
 *  it is kept as the text it came in, and whoever reads it treats it as an unknown file. */
export function picture(b64) {
  if (typeof b64 !== "string" || b64.length < 16 || b64.length > Math.ceil(MAX_IMAGE / 3) * 4) return false;
  let head;
  try { head = atob(b64.slice(0, 16)); } catch { return false; }
  return head.startsWith("\xff\xd8\xff") || head.startsWith("\x89PNG");
}

/** GC-20261229-7F3KQ2: day in Israel + six characters that are not mistaken for each other. */
export function reportNumber(now = new Date(), random = crypto.getRandomValues(new Uint8Array(6))) {
  const day = new Intl.DateTimeFormat("en-CA", { timeZone: "Asia/Jerusalem" }).format(now).replaceAll("-", "");
  const abc = "23456789ABCDEFGHJKMNPQRSTVWXYZ";
  return "GC-" + day + "-" + [...random].map((n) => abc[n % abc.length]).join("");
}

/** One picture, once, for whoever holds a pass that was written inside the account. Base64 text, as it is kept. */
async function collect(req, env, pass) {
  if (req.method !== "GET") return new Response(null, { status: 405, headers: { allow: "GET" } });
  const id = await env.REPORTS.get("pass:" + pass);
  const image = id && (await env.REPORTS.get("image:" + id, "stream"));
  if (!image) return json(404, { error: "not found" });
  await env.REPORTS.delete("pass:" + pass);
  return new Response(image, { headers: { "content-type": "text/plain; charset=us-ascii", "cache-control": "no-store", "x-content-type-options": "nosniff", "referrer-policy": "no-referrer" } });
}

async function body(req) {
  const reader = req.body?.getReader();
  if (!reader) return null;
  const parts = [];
  let n = 0;
  for (;;) {
    const { done, value } = await reader.read();
    if (done) break;
    n += value.length;
    if (n > MAX_BODY) { await reader.cancel(); return undefined; }
    parts.push(value);
  }
  try { return JSON.parse(await new Blob(parts).text()); } catch { return null; }
}

export default {
  async fetch(req, env) {
    const { pathname } = new URL(req.url);
    const pass = /^\/picture\/([0-9a-f]{64})$/.exec(pathname);
    if (pass) return collect(req, env, pass[1]);
    if (pathname !== "/report") return json(404, { error: "not found" });
    if (req.method !== "POST") return new Response(null, { status: 405, headers: { allow: "POST" } });
    // a web page of someone else cannot post here: browsers send Origin, the app does not
    if (req.headers.get("origin")) return json(403, { error: "not allowed" });
    if (!env.LIMIT) return json(503, { error: "not ready" }); // never open without its limit
    const { success } = await env.LIMIT.limit({ key: req.headers.get("cf-connecting-ip") ?? "none" });
    if (!success) return json(429, { error: "too many reports, try again in a minute" });
    const r = await body(req);
    if (r === undefined) return json(413, { error: "too large" });
    const what = text(r?.what, 4000);
    if (r?.app !== "GeekNet_Cashier" || !what) return json(400, { error: "bad report" });
    const ref = typeof r.ref === "string" && /^[0-9a-f-]{36}$/.test(r.ref) ? r.ref : null;
    const known = ref && (await env.REPORTS.get("ref:" + ref));
    if (known) return json(200, { id: known }); // the same report sent again after a lost answer
    const now = new Date();
    const dayKey = "count:" + now.toISOString().slice(0, 10);
    const count = Number((await env.REPORTS.get(dayKey)) ?? 0);
    if (count >= PER_DAY) return json(429, { error: "the inbox is full for today" });
    const image = r.image ?? null;
    if (image !== null && !picture(image)) return json(400, { error: "bad picture" });
    const id = reportNumber(now);
    const report = { id, received_at: now.toISOString(), status: "new", version: text(r.version, 40), what, details: text(r.details, 6000), contact: text(r.contact, 120), has_image: Boolean(image) };
    const keep = { expirationTtl: KEEP };
    if (image) await env.REPORTS.put("image:" + id, image, keep);
    await env.REPORTS.put("report:" + id, JSON.stringify(report), { ...keep, metadata: { status: "new", version: report.version, has_image: report.has_image, received_at: report.received_at } });
    if (ref) await env.REPORTS.put("ref:" + ref, id, { expirationTtl: 2 * 86400 });
    await env.REPORTS.put(dayKey, String(count + 1), { expirationTtl: 2 * 86400 });
    return json(201, { id });
  },
};
