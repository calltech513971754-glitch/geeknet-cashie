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
