// Compact always-on-top quota panel (tray → "חלון מכסות קטן", or the button on the Main Cashier).
// Same data as the main window; nothing here is estimated or invented: unknown stays "לא ידוע".
import { Maximize2, Square } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, onDataChanged } from "../api";
import { tokens } from "../format";
import { providerName } from "../i18n";
import type { ManagedRun, PlanAccountUsage, Summary } from "../types";
import { agentQuota } from "./AgentQuota";
import { ProviderGlyph } from "./common";
import { FableWatch } from "./FableWatch";
import { accountTitle, tidyPlan, untilText, windowLabel } from "./PlanUsage";
import { startOfTodayIso } from "../format";

const OTHERS = ["openai", "google", "xai"] as const;

function resetAt(iso: string): string {
  const d = new Date(iso);
  const same = d.toDateString() === new Date().toDateString();
  return same ? d.toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleString("he-IL", { weekday: "short", hour: "2-digit", minute: "2-digit" });
}

function Accounts({ list, now }: { list: PlanAccountUsage[]; now: number }) {
  return (
    <>
        {list.map(tidyPlan).map((a) => (
          <div key={a.account_id ?? "?"} className="mini-account" data-testid="mini-account">
            <div className="mini-name ltr">{accountTitle(a)}</div>
            {a.windows.length === 0 && <div className="hint">מכסה: לא ידוע{a.requests_7d ? ` · 7 ימים: ${tokens(a.tokens_7d ?? 0)} טוקנים` : ""}</div>}
            {a.windows.map((w) => (
              <div key={w.window} className="mini-row">
                <span>{windowLabel(w.window, true, w)}</span>
                <span className="mini-bar"><span style={{ width: `${Math.min(100, w.used_percentage ?? 0)}%`, background: (w.used_percentage ?? 0) >= 90 ? "var(--red)" : (w.used_percentage ?? 0) >= 70 ? "var(--warn)" : undefined }} /></span>
                <strong className="ltr">{w.used_percentage == null ? "לא ידוע" : `${Math.round(w.used_percentage)}%`}</strong>
                <span className="hint">{w.resets_at ? (w.reset_since_report ? "התאפס" : `${resetAt(w.resets_at)} · ${untilText(w.resets_at, now)}`) : ""}</span>
              </div>
            ))}
            {(() => { const q = agentQuota(a); return q && <div className="hint" data-testid="mini-agent">{q.name} · {q.text}</div>; })()}
          </div>
        ))}
    </>
  );
}

export function MiniPanel() {
  const [plans, setPlans] = useState<PlanAccountUsage[]>([]);
  const [sum, setSum] = useState<Summary | null>(null);
  const [runs, setRuns] = useState<ManagedRun[]>([]);
  const [msg, setMsg] = useState<string | null>(null);
  const [now, setNow] = useState(Date.now());
  const load = useCallback(async () => {
    const [p, s, r] = await Promise.all([api.planUsage().catch(() => []), api.summary(startOfTodayIso()), api.listRuns()]);
    setPlans(p.filter((a) => a.connected !== false)); setSum(s); setRuns(r); setNow(Date.now());
  }, []);
  useEffect(() => {
    load().catch((e) => setMsg(String(e)));
    let un: (() => void) | undefined;
    onDataChanged(() => { load().catch(() => {}); }).then((u) => { un = u; });
    const iv = setInterval(() => { load().catch(() => {}); }, 30_000);
    return () => { un?.(); clearInterval(iv); };
  }, [load]);
  const active = runs.filter((r) => r.state === "running").length;
  const stopAll = async () => {
    try { setMsg(`פעילויות מנוהלות שנעצרו (מקומית): ${await api.stopAllManaged()}`); } catch (e) { setMsg(String(e)); }
    load().catch(() => {});
  };
  const claude = plans.filter((p) => p.provider === "anthropic");
  return (
    <div className="mini" dir="rtl" data-testid="mini-panel">
      <div className="mini-head">
        <strong>GeekNet_Cashier · מכסות</strong>
        <button className="icon-btn" title="פתיחת האפליקציה" aria-label="פתיחת האפליקציה" onClick={() => api.focusMainWindow().catch(() => {})}><Maximize2 size={15} /></button>
      </div>
      <button className="btn danger mini-stop" onClick={stopAll} disabled={active === 0} title={active === 0 ? "אין פעילות מנוהלת פעילה" : undefined}>
        <Square size={14} /> עצירת כל הפעילות המנוהלת{active ? ` (${active})` : ""}
      </button>
      {msg && <div className="hint">{msg}</div>}
      <FableWatch compact />

      <section className="mini-provider">
        <div className="mini-title"><ProviderGlyph p="anthropic" /> Claude <span className="hint">· היום {tokens(sum?.by_provider.find((x) => x.provider === "anthropic")?.tokens_known ?? null)} טוקנים</span></div>
        {claude.length === 0 && <div className="hint">מכסת מנוי: לא ידוע עדיין (מגיע מ־Claude Code אחרי הבקשה הראשונה)</div>}
        <Accounts list={claude} now={now} />
      </section>

      {OTHERS.map((p) => {
        const ps = sum?.by_provider.find((x) => x.provider === p);
        return (
          <section key={p} className="mini-provider">
            <div className="mini-title"><ProviderGlyph p={p} /> {providerName[p]} <span className="hint">· היום {ps?.requests ? `${tokens(ps.tokens_known)} טוקנים` : "לא נספר שימוש"}</span></div>
            {plans.some((x) => x.provider === p)
              ? <Accounts list={plans.filter((x) => x.provider === p)} now={now} />
              : <div className="hint">{p === "openai" ? "מכסת מנוי: לא ידוע עדיין (מגיע מ־Codex אחרי הבקשה הראשונה)" : "מכסת מנוי: לא ידוע, עדיין אין מקור"}</div>}
          </section>
        );
      })}
    </div>
  );
}
