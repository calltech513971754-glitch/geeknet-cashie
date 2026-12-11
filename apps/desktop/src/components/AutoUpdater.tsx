// Automatic updates: check on start and every 6 hours; when a signed update exists and no managed
// agent is running, install it over the existing app (data, accounts and keys are kept).
import { useEffect, useState } from "react";
import { api } from "../api";
import type { AppInfo } from "../types";

export const autoUpdateOn = () => localStorage.getItem("autoUpdate") !== "off";
export const setAutoUpdate = (on: boolean) => localStorage.setItem("autoUpdate", on ? "on" : "off");

export function AutoUpdater({ info, firstDelayMs = 20_000, everyMs = 6 * 3600_000 }: { info: AppInfo | null; firstDelayMs?: number; everyMs?: number }) {
  const [msg, setMsg] = useState<string | null>(null);
  const configured = info?.updater_configured ?? false;
  useEffect(() => {
    if (!configured) return;
    let busy = false;
    const run = async () => {
      if (busy || !autoUpdateOn()) return;
      busy = true;
      try {
        const r = await api.checkUpdate();
        if (r.configured && r.available) {
          setMsg(`מתקין עדכון לגרסה ${r.version ?? ""}… הנתונים והחשבונות נשמרים`);
          setMsg(await api.installUpdate());
        }
      } catch (e) {
        // e.g. managed agents are running: try again on the next round
        setMsg(String(e));
      }
      busy = false;
    };
    const first = window.setTimeout(run, firstDelayMs);
    const iv = window.setInterval(run, everyMs);
    return () => { window.clearTimeout(first); window.clearInterval(iv); };
  }, [configured, firstDelayMs, everyMs]);
  if (!msg) return null;
  return <div className="banner demo" role="status" onClick={() => setMsg(null)}>{msg}</div>;
}
