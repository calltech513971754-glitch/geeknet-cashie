import { useEffect } from "react";
import { api, inTauri } from "../api";
import type { PlanAccountUsage } from "../types";
import { accountTitle, windowLabel } from "./PlanUsage";

/** Alert ~30 minutes before a quota that is already partly used resets, and again once it has reset. */
export const SOON_MS = 30 * 60_000;
const MIN_USED = 20;
const KEY = "reset-alerts-v1";

export type ResetAlert = { key: string; title: string; body: string };

const hm = (iso: string) => new Date(iso).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });

/** Pure: which alerts are due now. `seen` holds keys already shown (and the used % last seen before a reset). */
export function dueAlerts(plans: PlanAccountUsage[], now: number, seen: Record<string, number>): ResetAlert[] {
  const out: ResetAlert[] = [];
  for (const a of plans) {
    for (const w of a.windows) {
      if (!w.resets_at) continue;
      const t = new Date(w.resets_at).getTime();
      if (!Number.isFinite(t)) continue;
      const base = `${a.provider}:${a.account_id ?? "?"}:${w.window}:${w.resets_at}`;
      const who = `${accountTitle(a)} · ${windowLabel(w.window, true, w)}`;
      const used = w.used_percentage;
      if (!w.reset_since_report && used != null) {
        seen[`${base}:used`] = used;
        if (used >= MIN_USED && t - now <= SOON_MS && t > now && !seen[`${base}:soon`]) {
          out.push({ key: `${base}:soon`, title: "איפוס מכסה בקרוב", body: `${who}: נוצלו ${Math.round(used)}%, מתאפס בשעה ${hm(w.resets_at)}` });
        }
      }
      const before = seen[`${base}:used`];
      if (t <= now && now - t < 6 * 3600_000 && before != null && before >= MIN_USED && !seen[`${base}:done`]) {
        out.push({ key: `${base}:done`, title: "המכסה התאפסה", body: `${who}: התאפסה בשעה ${hm(w.resets_at)}. אפשר לחזור לעבוד.` });
      }
    }
  }
  return out;
}

function load(): Record<string, number> {
  try { return JSON.parse(localStorage.getItem(KEY) || "{}"); } catch { return {}; }
}

/** Mounted once in the main window (also runs while it is hidden in the tray). */
export function ResetAlerts() {
  useEffect(() => {
    if (!inTauri) return;
    const tick = () => api.planUsage().then((plans) => {
      const seen = load();
      const now = Date.now();
      for (const al of dueAlerts(plans, now, seen)) {
        seen[al.key] = now;
        api.notifyUser(al.title, al.body).catch(() => {});
      }
      // forget entries older than two weeks
      const cut = now - 14 * 86400_000;
      for (const [k, v] of Object.entries(seen)) if (!k.endsWith(":used") && v < cut) delete seen[k];
      localStorage.setItem(KEY, JSON.stringify(seen));
    }).catch(() => {});
    tick();
    const id = window.setInterval(tick, 60_000);
    return () => window.clearInterval(id);
  }, []);
  return null;
}
