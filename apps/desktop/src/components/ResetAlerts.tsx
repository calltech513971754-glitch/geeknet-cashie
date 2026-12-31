import { useEffect } from "react";
import { DUET_DAY, DUET_WEEK } from "./AgentQuota";
import { api, inTauri } from "../api";
import type { PlanAccountUsage } from "../types";
import { accountTitle, windowLabel } from "./PlanUsage";

/** Alert ~30 minutes before a quota that is already partly used resets, and again once a new reading shows that it did.
 *  Only for accounts signed in on this computer: an alert about another account sends the owner to a reset he doesn't have. */
export const SOON_MS = 30 * 60_000;
const MIN_USED = 20;
/** A drop this big before the known time is a reset that the maker gave early. */
const EARLY_DROP = 15;
const KEY = "reset-alerts-v2";

export type ResetAlert = { key: string; title: string; body: string };
type Reading = { used: number; resets_at: string | null; at: string };
export type Seen = { shown: Record<string, number>; last: Record<string, Reading> };

const hm = (iso: string) => new Date(iso).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });

/** Which alerts are due now. Changes `seen.last` (the newest reading of each quota); the caller writes `seen.shown`. */
export function dueAlerts(plans: PlanAccountUsage[], now: number, seen: Seen): ResetAlert[] {
  const out: ResetAlert[] = [];
  for (const a of plans) {
    if (a.connected === false) continue;
    for (const w of a.windows) {
      if (w.window === DUET_DAY || w.window === DUET_WEEK) continue; // read only when the page is open: may be days old
      const used = w.used_percentage;
      if (used == null || w.reset_since_report) continue; // no reading since the reset: nothing is known yet
      const id = `${a.provider}:${a.account_id ?? a.account_label ?? "?"}:${w.window}`;
      const who = `${accountTitle(a)} · ${windowLabel(w.window, true, w)}`;
      const t = w.resets_at ? new Date(w.resets_at).getTime() : NaN;
      if (used >= MIN_USED && t - now <= SOON_MS && t > now && !seen.shown[`${id}:${w.resets_at}:soon`]) {
        out.push({ key: `${id}:${w.resets_at}:soon`, title: "איפוס מכסה בקרוב", body: `${who}: נוצלו ${Math.round(used)}%, האיפוס בשעה ${hm(w.resets_at!)}` });
      }
      const old = seen.last[id];
      const at = Date.parse(w.observed_at);
      const newer = old != null && at > Date.parse(old.at);
      if (newer && old.used >= MIN_USED && used < old.used) {
        const planned = old.resets_at != null && Date.parse(old.resets_at) <= at;
        const moved = w.resets_at != null && old.resets_at != null && Math.abs(Date.parse(w.resets_at) - Date.parse(old.resets_at)) > 10 * 60_000;
        const early = !planned && moved && old.used - used >= EARLY_DROP;
        const key = `${id}:${old.at}:done`;
        if ((planned || early) && now - at < 6 * 3600_000 && !seen.shown[key]) {
          out.push({ key, title: early ? "המכסה התאפסה לפני הזמן" : "המכסה התאפסה", body: `${who}: הניצול ירד מ־${Math.round(old.used)}% ל־${Math.round(used)}%. אפשר להמשיך לעבוד.` });
        }
      }
      if (!old || newer) seen.last[id] = { used, resets_at: w.resets_at, at: w.observed_at };
    }
  }
  return out;
}

function load(): Seen {
  try { const s = JSON.parse(localStorage.getItem(KEY) || "{}") as Partial<Seen>; return { shown: s.shown ?? {}, last: s.last ?? {} }; } catch { return { shown: {}, last: {} }; }
}

/** Mounted once in the main window (also runs while it is hidden in the tray). */
export function ResetAlerts() {
  useEffect(() => {
    if (!inTauri) return;
    const tick = () => api.planUsage().then((plans) => {
      const seen = load();
      const now = Date.now();
      for (const al of dueAlerts(plans, now, seen)) {
        seen.shown[al.key] = now;
        api.notifyUser(al.title, al.body).catch(() => {});
      }
      const cut = now - 14 * 86400_000; // forget entries older than two weeks
      for (const [k, v] of Object.entries(seen.shown)) if (v < cut) delete seen.shown[k];
      for (const [k, v] of Object.entries(seen.last)) if (new Date(v.at).getTime() < now - 60 * 86400_000) delete seen.last[k];
      localStorage.setItem(KEY, JSON.stringify(seen));
    }).catch(() => {});
    tick();
    const id = window.setInterval(tick, 60_000);
    return () => window.clearInterval(id);
  }, []);
  return null;
}
