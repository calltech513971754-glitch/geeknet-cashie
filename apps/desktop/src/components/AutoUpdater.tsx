// Automatic updates: check on start and every 30 minutes (owner's request 2026-12-12, every 30 min since 2026-12-18); when a signed update exists and no managed
// agent is running, install it over the existing app (data, accounts and keys are kept).
import { RefreshCw } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import type { AppInfo } from "../types";

export const autoUpdateOn = () => localStorage.getItem("autoUpdate") !== "off";
export const setAutoUpdate = (on: boolean) => localStorage.setItem("autoUpdate", on ? "on" : "off");

export function AutoUpdater({ info, firstDelayMs = 20_000, everyMs = 1800_000, onPending }: { info: AppInfo | null; firstDelayMs?: number; everyMs?: number; onPending?: (version: string | null) => void }) {
  const [msg, setMsg] = useState<string | null>(null);
  const [phase, setPhase] = useState<"idle" | "checking" | "installing">("idle");
  const [lastCheck, setLastCheck] = useState<{ at: number; ok: boolean; next: number } | null>(null);
  const configured = info?.updater_configured ?? false;
  useEffect(() => {
    if (!configured) return;
    let busy = false;
    const run = async () => {
      if (busy) return;
      busy = true;
      // automatic install off: still look, so the version badge can show that an update waits
      if (!autoUpdateOn()) {
        try { const r = await api.checkUpdate(); onPending?.(r.configured && r.available ? r.version ?? "" : null); } catch { /* next round */ }
        busy = false;
        return;
      }
      setPhase("checking");
      let ok = true;
      try {
        const r = await api.checkUpdate();
        onPending?.(r.configured && r.available ? r.version ?? "" : null);
        if (r.configured && r.available) {
          setPhase("installing");
          setMsg(`מתקין עדכון לגרסה ${r.version ?? ""}… הנתונים והחשבונות נשמרים`);
          setMsg(await api.installUpdate());
        }
      } catch (e) {
        // e.g. managed agents are running: try again on the next round
        ok = false;
        setMsg(String(e));
      }
      const at = Date.now();
      setLastCheck({ at, ok, next: at + everyMs });
      setPhase("idle");
      busy = false;
    };
    const first = window.setTimeout(run, firstDelayMs);
    const iv = window.setInterval(run, everyMs);
    return () => { window.clearTimeout(first); window.clearInterval(iv); };
  }, [configured, firstDelayMs, everyMs]); // eslint-disable-line react-hooks/exhaustive-deps
  const hm = (t: number) => new Date(t).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });
  return (
    <>
      {configured && autoUpdateOn() && (
        <div className={`update-chip ${phase !== "idle" ? "busy" : ""}`} role="status" aria-live="polite" data-testid="update-chip"
          title="האפליקציה בודקת עדכונים כל חצי שעה ומתקינה אותם לבד כשאין סוכן מנוהל פעיל">
          <RefreshCw size={13} className={phase !== "idle" ? "spin" : ""} />
          {phase === "checking" ? "בודק עדכונים…" : phase === "installing" ? "מתקין עדכון…"
            : lastCheck ? `${lastCheck.ok ? "נבדק" : "הבדיקה נכשלה"} ב־${hm(lastCheck.at)} · הבאה ב־${hm(lastCheck.next)}` : "בדיקת עדכונים בעוד רגע"}
        </div>
      )}
      {msg && <div className="banner demo" role="status" onClick={() => setMsg(null)}>{msg}</div>}
    </>
  );
}
