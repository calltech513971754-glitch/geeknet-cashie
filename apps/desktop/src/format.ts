import type { RequestRow } from "./types";

/** Money from a decimal string. Missing stays missing (never "$0"). */
export function money(v: string | null | undefined, currency = "USD"): string {
  if (v == null) return "—";
  const n = Number(v);
  if (!Number.isFinite(n)) return "—";
  const sym = currency === "USD" ? "$" : currency === "ILS" ? "₪" : currency + " ";
  return `${sym}${n.toFixed(n !== 0 && Math.abs(n) < 0.01 ? 4 : 2)}`;
}

export function tokens(n: number | null | undefined): string {
  if (n == null) return "—";
  if (n >= 1_000_000) return `${(n / 1_000_000).toFixed(2)}M`;
  if (n >= 10_000) return `${(n / 1000).toFixed(1)}K`;
  return n.toLocaleString("en-US");
}

export function modelLabel(r: RequestRow, autoUnknown: string, unknown: string): string {
  const m = r.model_reported ?? r.model_requested ?? r.model_displayed;
  if (!m) return unknown;
  if (!r.model_reported && /^auto$/i.test(m)) return autoUnknown;
  return m;
}

export function startOfTodayIso(): string {
  const d = new Date();
  d.setHours(0, 0, 0, 0);
  return d.toISOString();
}

export function time(iso: string): string {
  try {
    return new Date(iso).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });
  } catch {
    return iso;
  }
}

const pad = (n: number) => String(n).padStart(2, "0");

/** Local time with its day: "09:04" today, "אתמול 17:30", else "18.12 14:02" (with the year when it is not this one). */
export function stamp(iso: string, now = new Date()): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const hm = `${pad(d.getHours())}:${pad(d.getMinutes())}`;
  if (d.toDateString() === now.toDateString()) return hm;
  const y = new Date(now);
  y.setDate(y.getDate() - 1);
  if (d.toDateString() === y.toDateString()) return `אתמול ${hm}`;
  return `${d.getDate()}.${d.getMonth() + 1}${d.getFullYear() === now.getFullYear() ? "" : `.${d.getFullYear()}`} ${hm}`;
}

/** A conversation name people can read. A name taken from the first message may be only the path of an attached
 *  file (`@"C:\\...\\image.png"`): that part is dropped, and null means there is no real name. */
export function cleanName(name: string | null | undefined): string | null {
  const t = (name ?? "").replace(/@"[^"]*(?:"|$)/g, " ").replace(/\s+/g, " ").trim();
  return t === "" || t === "…" ? null : t;
}

/** "claude-opus-5-5" → "Opus 5.5", "grok-4.7" → "Grok 4.7". Anything else stays exactly as reported. */
export function niceModel(m: string): string {
  const c = /^claude-([a-z]+)-(\d+)(?:-(\d{1,2}))?(?:-\d{8})?$/.exec(m);
  if (c) return `${c[1][0].toUpperCase()}${c[1].slice(1)} ${c[2]}${c[3] ? `.${c[3]}` : ""}`;
  const g = /^grok-(\d+(?:\.\d+)?)$/.exec(m);
  return g ? `Grok ${g[1]}` : m;
}

const AGENT: Record<string, string> = { "workflow-subagent": "סוכן משנה", "general-purpose": "סוכן משנה", "web-fetch": "סוכן משנה · קריאת אתרים" };
export const agentName = (a: string | null | undefined): string | null => (a ? AGENT[a] ?? a : null);
