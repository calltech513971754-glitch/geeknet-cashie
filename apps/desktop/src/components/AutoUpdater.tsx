// Automatic updates: check on start and every 30 minutes (owner's request 2026-12-12, every 30 min since 2026-12-18); when a signed update exists and no managed
// agent is running, install it over the existing app (data, accounts and keys are kept).
import { RefreshCw, X } from "lucide-react";
import { useContext, useEffect, useState } from "react";
import { createPortal } from "react-dom";
import { api } from "../api";
import { LangCtx, localeOf, useT } from "../i18n";
import type { AppInfo } from "../types";

export const autoUpdateOn = () => localStorage.getItem("autoUpdate") !== "off";
export const setAutoUpdate = (on: boolean) => localStorage.setItem("autoUpdate", on ? "on" : "off");

export function AutoUpdater({ info, firstDelayMs = 20_000, everyMs = 1800_000, onPending }: { info: AppInfo | null; firstDelayMs?: number; everyMs?: number; onPending?: (version: string | null) => void }) {
  const t = useT();
  const lang = useContext(LangCtx);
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
          setMsg(t("up_installing", r.version ?? ""));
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
  const hm = (at: number) => new Date(at).toLocaleTimeString(localeOf(lang), { hour: "2-digit", minute: "2-digit" });
  return (
    <>
      {configured && autoUpdateOn() && (
        <div className={`update-chip ${phase !== "idle" ? "busy" : ""}`} role="status" aria-live="polite" data-testid="update-chip"
          title={t("chip_title")}>
          <RefreshCw size={14} aria-hidden className={phase !== "idle" ? "spin" : ""} />
          {phase === "checking" ? t("chip_checking") : phase === "installing" ? t("chip_installing")
            : lastCheck ? t(lastCheck.ok ? "chip_ok" : "chip_failed", hm(lastCheck.at), hm(lastCheck.next)) : t("chip_soon")}
        </div>
      )}
      {msg && createPortal(<div className="toast" role="status"><span>{msg}</span><button type="button" className="icon-btn sm" aria-label={t("close")} title={t("close")} onClick={() => setMsg(null)}><X size={16} aria-hidden /></button></div>, document.body)}
    </>
  );
}
