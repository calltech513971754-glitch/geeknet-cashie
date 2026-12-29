// node --test cloud/reports/worker.test.mjs
import assert from "node:assert/strict";
import { test } from "node:test";
import worker, { picture, reportNumber } from "./worker.js";

const kv = () => { const m = new Map(); return { m, get: async (k) => m.get(k) ?? null, put: async (k, v) => void m.set(k, v), delete: async (k) => void m.delete(k) }; };
const post = (env, body, headers = {}) => worker.fetch(new Request("https://x.example/report", { method: "POST", body: typeof body === "string" ? body : JSON.stringify(body), headers }), env);
const LIMIT = { limit: async () => ({ success: true }) };
const good = { app: "GeekNet_Cashier", version: "0.1.66", what: "הכפתור לא עובד", details: "Windows 11", contact: null, image: null, ref: "0f8fad5b-d9cb-469f-a165-70867728950e" };
const png = Buffer.from([0x89, 0x50, 0x4e, 0x47, ...Array(20).fill(7)]).toString("base64");

test("keeps a report with a picture, once per reference", async () => {
  const env = { REPORTS: kv(), LIMIT };
  const r = await post(env, { ...good, image: png });
  assert.equal(r.status, 201);
  const { id } = await r.json();
  assert.match(id, /^GC-\d{8}-[2-9A-Z]{6}$/);
  const saved = JSON.parse(env.REPORTS.m.get(`report:${id}`));
  assert.equal(saved.what, good.what);
  assert.equal(saved.has_image, true);
  assert.equal(env.REPORTS.m.get(`image:${id}`), png);
  const again = await post(env, { ...good, image: png });
  assert.deepEqual([again.status, (await again.json()).id], [200, id]);
  assert.equal([...env.REPORTS.m.keys()].filter((k) => k.startsWith("report:")).length, 1);
});
test("nothing can be read through the address", async () => {
  const env = { REPORTS: kv(), LIMIT };
  await post(env, good);
  for (const path of ["/", "/report", "/reports", "/report/GC-1"]) {
    const r = await worker.fetch(new Request(`https://x.example${path}`), env);
    assert.ok([404, 405].includes(r.status));
    assert.ok(!(await r.text()).includes("GC-"));
  }
});
test("a picture is given once, only for a pass that was written inside the account", async () => {
  const env = { REPORTS: kv(), LIMIT };
  const { id } = await (await post(env, { ...good, image: png })).json();
  const pass = "ab".repeat(32);
  const ask = (p, method = "GET") => worker.fetch(new Request(`https://x.example/picture/${p}`, { method }), env);
  assert.equal((await ask(pass)).status, 404);
  assert.equal((await ask(id)).status, 404);
  await env.REPORTS.put(`pass:${pass}`, id);
  assert.equal((await ask(pass, "POST")).status, 405);
  const r = await ask(pass);
  assert.deepEqual([r.status, await r.text(), r.headers.get("cache-control")], [200, png, "no-store"]);
  assert.match(r.headers.get("content-type"), /^text\/plain/);
  assert.equal((await ask(pass)).status, 404);
  assert.ok(env.REPORTS.m.has(`image:${id}`));
});
test("refuses web pages, other apps, empty and broken reports, other files, floods and a full day", async () => {
  const env = { REPORTS: kv(), LIMIT };
  assert.equal((await post(env, good, { origin: "https://evil.example" })).status, 403);
  assert.equal((await post(env, { ...good, app: "x" })).status, 400);
  assert.equal((await post(env, { ...good, what: "  " })).status, 400);
  assert.equal((await post(env, "{")).status, 400);
  assert.equal((await post(env, { ...good, image: Buffer.from("<svg xmlns='x'><script>").toString("base64") })).status, 400);
  assert.equal((await post(env, "x".repeat(5 * 1024 * 1024))).status, 413);
  assert.equal(env.REPORTS.m.size, 0);
  assert.equal((await post({ ...env, LIMIT: { limit: async () => ({ success: false }) } }, good)).status, 429);
  assert.equal((await post({ REPORTS: env.REPORTS }, good)).status, 503);
  await env.REPORTS.put(`count:${new Date().toISOString().slice(0, 10)}`, "100");
  assert.equal((await post(env, good)).status, 429);
});
test("the number carries the day in Israel", () => {
  assert.match(reportNumber(new Date("2026-12-28T22:30:00Z")), /^GC-20261229-/);
  assert.equal(picture("%%%%%%%%%%%%%%%%%%%%"), false);
});
