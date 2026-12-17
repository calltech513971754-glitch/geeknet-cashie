import { Activity, Bell, Coins, Layers, Pause, PieChart, Square, Users } from "lucide-react";
import { useCallback, useEffect, useState, type ReactNode } from "react";
import { api, type ToolStatus } from "../api";
import { Card, Empty, Pager, ProviderGlyph, StateBadge, useSize } from "../components/common";
import { money, modelLabel, startOfTodayIso, time, tokens } from "../format";
import { providerName, useT } from "../i18n";
import type { Account, AlertRow, BudgetStatus, ManagedRun, PlanAccountUsage, RequestRow, Summary } from "../types";
import { PlanUsage } from "../components/PlanUsage";
import { SplitPane } from "../components/SplitPane";
import { RequestDetails } from "./RequestDetails";
import { FableWatch } from "../components/FableWatch";
import { CTL_LABEL, controllable } from "../components/SessionControl";

const PROVIDERS = ["anthropic", "openai", "google", "xai"] as const;
// Heights in px; they must match .activity in styles.css.
const ROW_H = 44;
const HEAD_H = 34;

/** One number of the day; a click opens the screen behind it. */
function Kpi({ label, value, note, icon, tint, alert, onClick }: { label: string; value: string; note: string; icon: ReactNode; tint: string; alert?: boolean; onClick: () => void }) {
  return (
    <button className={`card kpi ${alert ? "alert" : ""}`} onClick={onClick} title={note}>
      <span className="ico" style={{ background: tint }} aria-hidden>{icon}</span>
      <span className="kpi-text">
        <span className="label">{label}</span>
        <span className="value ltr">{value}</span>
        <span className="note">{note}</span>
      </span>
    </button>
  );
}

export function Home({ provider, refreshKey, go }: { provider: string | null; refreshKey: number; go: (p: string) => void }) {
  const t = useT();
  const [sum, setSum] = useState<Summary | null>(null);
  const [rows, setRows] = useState<RequestRow[]>([]);
  const [runs, setRuns] = useState<ManagedRun[]>([]);
  const [budgets, setBudgets] = useState<BudgetStatus[]>([]);
  const [alerts, setAlerts] = useState<AlertRow[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [plans, setPlans] = useState<PlanAccountUsage[]>([]);
  const [page, setPage] = useState(0);
  const [tools, setTools] = useState<ToolStatus[]>([]);
  const [box, size] = useSize<HTMLDivElement>();
  const [selected, setSelected] = useState<RequestRow | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [ctl, setCtl] = useState<Record<string, string>>({});
  const [telemetry, setTelemetry] = useState<{ needed: boolean; onlyHook: boolean; conflict: boolean; tokenOk: boolean } | null>(null);
  const [telemetryErr, setTelemetryErr] = useState<string | null>(null);

  const load = useCallback(async () => {
    const since = startOfTodayIso();
    const [s, r, ru, b, a, ac, pl] = await Promise.all([
      api.summary(since),
      api.listRequests({ provider: provider ?? undefined, limit: 200 }),
      api.listRuns(),
      api.budgetStatus(),
      api.listAlerts(false),
      api.listAccounts(),
      api.planUsage().catch(() => [] as PlanAccountUsage[]),
    ]);
    setSum(s); setRows(r); setRuns(ru); setBudgets(b); setAlerts(a); setAccounts(ac); setPlans(pl);
  }, [provider]);

  useEffect(() => { load().catch((e) => setMsg(String(e))); }, [load, refreshKey]);
  const loadCtl = useCallback(() => {
    api.sessionControls().then((c) => setCtl(Object.fromEntries(c.sessions.map((s) => [s.session_id, s.state])))).catch(() => setCtl({}));
  }, []);
  useEffect(loadCtl, [loadCtl, refreshKey]);
  useEffect(() => setPage(0), [provider]);
  useEffect(() => { api.toolStatus().then(setTools).catch(() => setTools([])); }, [refreshKey]);
  useEffect(() => {
    api.claudeTelemetryPlan()
      .then((p) => setTelemetry({ needed: p.changed_keys.length > 0, onlyHook: p.changed_keys.every((k) => k.startsWith("hooks.") || k.startsWith("statusLine")), conflict: p.conflicts.length > 0, tokenOk: p.token_persisted }))
      .catch((e) => { setTelemetry(null); setTelemetryErr(String(e)); });
  }, [refreshKey]);
  const enableTelemetry = async () => {
    try {
      const r = await api.claudeTelemetryApply(false);
      setMsg(`ניטור בזמן אמת ל־Claude Code הופעל${r.backup ? " (ההגדרות הקודמות גובו)" : ""}${r.statusline_conflict ? ". יש לך כבר שורת סטטוס משלך ולכן מכסת המנוי לא הופעלה — ראה הגדרות" : ""}. סגור ופתח מחדש את Claude Code — הנתונים יופיעו כאן תוך שניות מכל בקשה.`);
      setTelemetry({ needed: false, onlyHook: false, conflict: false, tokenOk: true });
    } catch (e) { setMsg(String(e)); }
  };

  const ps = provider ? sum?.by_provider.find((p) => p.provider === provider) : null;
  const reqToday = provider ? ps?.requests ?? 0 : sum?.requests ?? 0;
  // nothing was observed today: a counted zero, not an unknown value (unknown stays "—")
  const cost = sum && reqToday === 0 ? "0" : provider ? ps?.cost_known ?? null : sum?.cost_known ?? null;
  const tok = sum && reqToday === 0 ? 0 : provider ? ps?.tokens_known ?? null : sum?.tokens_known ?? null;
  const missingCost = provider ? ps?.requests_without_cost ?? 0 : sum?.requests_without_cost ?? 0;
  const activeRuns = runs.filter((r) => r.state === "running" && (!provider || r.provider === provider));
  const monthly = budgets.find((b) => b.budget.period === "month");
  // as many rows as fit the window; the rest is on the next pages (no scrollbar)
  const perPage = size ? Math.max(1, Math.floor((size.h - HEAD_H) / ROW_H)) : Math.max(1, rows.length);
  const pages = Math.max(1, Math.ceil(rows.length / perPage));
  const at = Math.min(page, pages - 1);
  const shown = rows.slice(at * perPage, (at + 1) * perPage);
  const actionCol = activeRuns.length > 0 || shown.some(controllable);

  const stopRun = async (id: string) => {
    try { setMsg(`עצירה: ${await api.stopRunNow(id)} — נעצר מייד מקומית; אין אישור מהספק שהחיוב נעצר`); } catch (e) { setMsg(String(e)); }
    load();
  };
  const stopAll = async () => {
    try { setMsg(`נעצרו ${await api.stopAllManaged()} פעילויות מנוהלות (מקומית)`); } catch (e) { setMsg(String(e)); }
    load();
  };

  return (
    <div className="home">
      {telemetryErr && !telemetryErr.includes("זמין רק באפליקציית") && (!provider || provider === "anthropic") && (
        <div className="banner demo" role="alert"><Activity /> לא ניתן לבדוק את הגדרות Claude Code: {telemetryErr}<span style={{ flex: 1 }} /><button className="btn" onClick={() => go("settings")}>להגדרות</button></div>
      )}
      {telemetry?.needed && (!provider || provider === "anthropic") && (
        <div className="banner demo" role="status">
          <Activity /> {telemetry.onlyHook ? "ניטור Claude Code פעיל — חסרים זיהוי פרויקט, מכסת המנוי ושמות השיחות" : "Claude Code עדיין לא שולח נתונים בזמן אמת לאפליקציה"}
          <span className="sub">{telemetry.conflict ? "• קיים יעד טלמטריה אחר — ראה הגדרות" : !telemetry.tokenOk ? "• מאגר האישורים לא זמין" : "• לחיצה אחת, עם גיבוי של קובץ ההגדרות"}</span>
          <span style={{ flex: 1 }} />
          <button className="btn primary" onClick={enableTelemetry} disabled={telemetry.conflict || !telemetry.tokenOk} title={telemetry.conflict ? "קיים יעד טלמטריה אחר" : !telemetry.tokenOk ? "מאגר האישורים לא זמין" : undefined}>{telemetry.onlyHook ? "הפעל מכסות ושמות שיחות" : "הפעל ניטור בזמן אמת"}</button>
          <button className="btn roomy-only" onClick={() => go("agents")}>או הפעל Claude Code מכאן</button>
        </div>
      )}
      {msg && <div className="hint" role="status" style={{ fontWeight: 600 }}>{msg}</div>}
      {(!provider || provider === "anthropic") && <FableWatch />}
      <div className="kpis">
        <Kpi label={t("kpi_cost")} value={money(cost)} note={`${sum && reqToday === 0 ? "לא נספרו בקשות היום" : cost == null ? t("unknown") : t("kpi_cost_note")}${missingCost > 0 ? ` · ${missingCost} ללא עלות` : ""}`} icon={<Coins color="#14b8a6" />} tint="#e6f7f3" onClick={() => go("reports")} />
        <Kpi label={t("kpi_tokens")} value={tokens(tok)} note={sum && reqToday === 0 ? "לא נספרו בקשות היום" : t("kpi_tokens_note")} icon={<Layers color="#7c4dff" />} tint="#efe8ff" onClick={() => go("reports")} />
        <Kpi label={t("monthly_budget")} value={monthly?.percent != null ? `${Math.round(monthly.percent)}%` : monthly ? "—" : "אין"}
          note={monthly ? `${money(monthly.spent_known, monthly.budget.currency)} ${t("limit")} ${money(monthly.budget.limit_amount, monthly.budget.currency)}${monthly.requests_without_cost > 0 ? ` · ${monthly.requests_without_cost} ללא עלות` : ""}` : "לא הוגדר תקציב · לחץ להגדרה"}
          icon={<PieChart color="#d97706" />} tint="#fff4df" alert={(monthly?.percent ?? 0) >= 100} onClick={() => go("budgets")} />
        <Kpi label={t("kpi_agents")} value={String(activeRuns.length)} note="מנוהלים על ידי המערכת" icon={<Users color="#3b82f6" />} tint="#e6f1ff" onClick={() => go("agents")} />
        <Kpi label={t("kpi_alerts")} value={String(alerts.length)} note={alerts[0] ? `${alerts[0].title} · ${alerts[0].evidence}` : "אין התראות פתוחות"} icon={<Bell color="#e11d48" />} tint="#ffe4e6" alert={alerts.length > 0} onClick={() => go("alerts")} />
      </div>

      <SplitPane
        className="home-main"
        storageKey="homeSplit"
        defaultRatio={1 / 2.2}
        labels={{ divider: "גרור כדי להרחיב או לצמצם את העמודות (חצים במקלדת, לחיצה כפולה לאיפוס)", swap: "החלף צדדים בין העמודות" }}
        first={<PlanUsage plans={plans} provider={provider} onChanged={() => api.planUsage().then(setPlans).catch(() => {})} />}
        second={<Card
          className="fit-card activity"
          title={<><Activity size={18} color="#7c4dff" /> {t("live_activity")}</>}
          extra={activeRuns.length > 0 ? <button className="btn danger" onClick={stopAll}><Square size={15} /> {t("stop_managed")}</button> : undefined}
        >
          <div className="fit" ref={box} aria-label={t("live_activity")}>
            <table>
              <thead>
                <tr>
                  <th className="c-time">שעה</th><th>שיחה / מנוי</th><th className="c-model">{t("col_model")}</th><th className="c-tok">טוקנים</th><th className="c-proj">{t("col_project")}</th><th className="c-state">{t("col_state")}</th>{actionCol && <th className="c-act">{t("col_action")}</th>}
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && (
                  <tr><td colSpan={7}><Empty>{t("empty_activity")}</Empty></td></tr>
                )}
                {shown.map((r) => {
                  const run = r.parent_agent ? runs.find((x) => x.id === r.parent_agent) : undefined;
                  const managed = run && run.state === "running";
                  const partial = r.usage.input_total == null && r.cost_amount == null;
                  const model = modelLabel(r, t("model_auto_unknown"), t("unknown"));
                  return (
                    <tr key={r.id} onClick={() => setSelected(r)} tabIndex={0} title="לחץ לפרטים" onKeyDown={(e) => e.key === "Enter" && setSelected(r)}>
                      <td className="ltr muted">{time(r.first_seen_at)}</td>
                      <td>
                        <div className="conv">
                          <ProviderGlyph p={r.provider ?? ""} />
                          <div>
                            <div className="conv-name" title={r.session_name ?? undefined}>{r.session_name ?? <span className="muted">{r.session_id ? fallbackTitle(r) : providerName[r.provider ?? ""] ?? t("unknown")}</span>}</div>
                            <div className="hint ltr" title={r.account_label ?? r.account_id ?? undefined}>{r.account_label ?? (r.account_id ? `${r.account_id.slice(0, 8)}…` : "")}</div>
                          </div>
                        </div>
                      </td>
                      <td title={model}><span className={r.model_reported ? "ltr" : ""}>{model}</span></td>
                      <td className="ltr"><strong>{tokens(r.usage.input_total != null && r.usage.output_total != null ? r.usage.input_total + r.usage.output_total : null)}</strong></td>
                      <td className="c-proj" title={`${t("col_machine")}: ${r.machine ?? t("unknown")}`}>{r.project ?? <span className="muted">{t("unknown")}</span>}</td>
                      <td className="c-state">{r.session_id && ctl[r.session_id] && ctl[r.session_id] !== "stop" ? <span className="badge" title="לחץ על השורה לשליטה בשיחה">{CTL_LABEL[ctl[r.session_id]]}</span> : managed ? <StateBadge state="running" /> : <StateBadge state={partial ? "partial" : "completed"} />}</td>
                      {actionCol && <td onClick={(e) => e.stopPropagation()}>
                        {managed ? (
                          <button className="btn danger" onClick={() => stopRun(run!.id)} title={t("stop_now_hint")}><Square size={13} /> {t("stop")}</button>
                        ) : controllable(r) ? (
                          <button className="btn" onClick={() => setSelected(r)} title="עצור, השהה או העבר את השיחה לסשן חדש"><Pause size={13} /> שליטה</button>
                        ) : (
                          <button className="btn ghost-muted" disabled title={t("no_control_reason")}>{t("no_control")}</button>
                        )}
                      </td>}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <Pager page={at} pages={pages} label={`${at * perPage + 1}–${Math.min(rows.length, (at + 1) * perPage)} מתוך ${rows.length}`} onPage={setPage} />
        </Card>}
      />

      <div className="providers">
        {PROVIDERS.map((p) => {
          const ps = sum?.by_provider.find((x) => x.provider === p);
          const n = ps?.requests ?? 0;
          const keyOk = accounts.some((a) => a.provider === p && a.status === "connected");
          const web = p === "google" || p === "xai";
          // "connected" only once data really arrived from that route; installed-but-silent says so
          const relevant = tools.filter((x) => x.tool === "browser" || (p === "xai" && x.tool === "grok_build"));
          const counted = web && relevant.some((x) => x.state === "counted");
          const silent = web && !counted && relevant.some((x) => x.state === "waiting");
          const linked = counted;
          // Google's Gemini desktop app keeps no usage record and reports nothing (checked on a real install)
          const geminiApp = p === "google" && tools.some((x) => x.tool === "gemini_app" && x.state === "unsupported");
          const hint = n > 0 ? "" : geminiApp ? "אפליקציית Gemini למחשב לא שומרת ולא מדווחת שימוש, ולכן אי אפשר לספור בה הודעות או טוקנים. נספרות רק הודעות שנשלחות באתר gemini.google.com בכרום עם התוסף" : counted ? `${providerName[p]} נספר בעבר, אבל היום עוד לא נספרה הודעה` : silent ? "תוסף הדפדפן הותקן אבל עוד לא שלח אף נתון. כנראה שלא נטען בפרופיל הדפדפן שבו אתה גולש: הגדרות ← חיבור כלים ← אתרי AI בדפדפן" : web ? `באתר של ${providerName[p]} הספק לא מדווח טוקנים. לספירת הודעות: הגדרות ← חיבור כלים ← אתרי AI בדפדפן` : keyOk ? "המפתח תקין, אבל שום שימוש לא נספר היום. חיבור מפתח לא מושך שימוש: צריך לחבר את הכלי בהגדרות" : "לא נספר שימוש היום. לחץ כדי לחבר את הכלי בהגדרות";
          return (
            <button key={p} className="card provider" onClick={() => go(n > 0 ? "accounts" : "settings")} title={hint || "לחשבונות"}>
              <ProviderGlyph p={p} size={22} />
              <span className="provider-text">
                <strong>{providerName[p]}</strong>
                <span className="hint" data-testid={`counting-${p}`}>{n > 0 ? `נספרו היום ${n} בקשות` : geminiApp ? "האפליקציה למחשב לא ניתנת למדידה" : linked ? "נספר בעבר, היום עוד לא" : silent ? "התוסף עוד לא שלח נתונים" : web ? "לספירה באתר: התקן תוסף דפדפן" : keyOk ? "מפתח תקין, לא נספר שימוש היום" : "לא נספר שימוש היום"}</span>
              </span>
              <span className={`dot-state ${n > 0 ? "ok" : keyOk || linked ? "warn" : ""}`} aria-hidden />
              <strong className="ltr">{n > 0 ? money(ps?.cost_known ?? null) : ""}</strong>
            </button>
          );
        })}
      </div>

      {selected && <RequestDetails r={selected} onClose={() => setSelected(null)} onChange={loadCtl} />}
    </div>
  );
}

/** Same fallback as the backend: provider · project · date · short id. Never "untitled". */
function fallbackTitle(r: { provider: string | null; project: string | null; first_seen_at: string; session_id: string | null }) {
  const short = (r.session_id ?? "").replace(/[^a-zA-Z0-9]/g, "").slice(0, 6);
  return [providerName[r.provider ?? ""] ?? "שיחה", r.project, r.first_seen_at.slice(0, 10), `#${short}`].filter(Boolean).join(" · ");
}
