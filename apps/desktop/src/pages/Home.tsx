import { Activity, BarChart3, Bell, Coins, Layers, Link, PieChart, Square, TriangleAlert, Users } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { AccountStatus, Card, Certainty, Empty, ProviderGlyph, StateBadge } from "../components/common";
import { money, modelLabel, startOfTodayIso, tokens } from "../format";
import { providerName, useT } from "../i18n";
import type { Account, AlertRow, BudgetStatus, ManagedRun, PlanAccountUsage, RequestRow, Summary } from "../types";
import { PlanUsage } from "../components/PlanUsage";
import { RequestDetails } from "./RequestDetails";

const PROVIDERS = ["anthropic", "openai", "google", "xai"] as const;
const barColor: Record<string, string> = { anthropic: "#a37bff", openai: "#5aa7ff", google: "#4fd1e8", xai: "#9cc8ff" };

export function Home({ provider, refreshKey, go }: { provider: string | null; refreshKey: number; go: (p: string) => void }) {
  const t = useT();
  const [sum, setSum] = useState<Summary | null>(null);
  const [rows, setRows] = useState<RequestRow[]>([]);
  const [runs, setRuns] = useState<ManagedRun[]>([]);
  const [budgets, setBudgets] = useState<BudgetStatus[]>([]);
  const [alerts, setAlerts] = useState<AlertRow[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [plans, setPlans] = useState<PlanAccountUsage[]>([]);
  const [selected, setSelected] = useState<RequestRow | null>(null);
  const [side, setSide] = useState<"plans" | "cost" | "conn">("plans");
  const [msg, setMsg] = useState<string | null>(null);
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
  const cost = provider ? ps?.cost_known ?? null : sum?.cost_known ?? null;
  const tok = provider ? ps?.tokens_known ?? null : sum?.tokens_known ?? null;
  const missingCost = provider ? ps?.requests_without_cost ?? 0 : sum?.requests_without_cost ?? 0;
  const activeRuns = runs.filter((r) => r.state === "running" && (!provider || r.provider === provider));
  const maxCost = Math.max(0.0001, ...(sum?.by_provider ?? []).map((p) => Number(p.cost_known ?? 0)));
  const monthly = budgets.find((b) => b.budget.period === "month");

  const stopRun = async (id: string) => {
    try { setMsg(`עצירה: ${await api.stopRunNow(id)} — נעצר מייד מקומית; אין אישור מהספק שהחיוב נעצר`); } catch (e) { setMsg(String(e)); }
    load();
  };
  const stopAll = async () => {
    try { setMsg(`נעצרו ${await api.stopAllManaged()} פעילויות מנוהלות (מקומית)`); } catch (e) { setMsg(String(e)); }
    load();
  };

  const showPlans = !provider || provider === "anthropic" || plans.some((p) => p.provider === provider);
  const sideTab = side === "plans" && !showPlans ? "cost" : side;
  const sideTabs: [typeof side, string][] = [...(showPlans ? [["plans", "מכסות מנוי"] as [typeof side, string]] : []), ["cost", "עלות ותקציב"], ["conn", "חיבורים"]];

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
          <button className="btn" onClick={() => go("agents")}>או הפעל Claude Code מכאן</button>
        </div>
      )}
      {alerts[0] ? (
        <div className="banner" role="alert">
          <TriangleAlert /> {alerts[0].title} <span className="sub">• {alerts[0].evidence}</span>
          <span style={{ flex: 1 }} />
          <Certainty kind={alerts[0].certainty === "reported" ? "reported" : "estimated"} />
          <button className="btn" onClick={() => go("alerts")}>פרטים</button>
        </div>
      ) : null}
      {msg && <div className="hint" role="status" style={{ fontWeight: 600 }}>{msg}</div>}
      <div className="kpis">
        <Card className="kpi">
          <div>
            <div className="label">{t("kpi_cost")}</div>
            <div className="value ltr">{money(cost)}</div>
            <div className="note">{cost == null ? t("unknown") : t("kpi_cost_note")}{missingCost > 0 && ` · ${missingCost} ללא עלות`}</div>
          </div>
          <div className="ico" style={{ background: "#e6f7f3" }}><Coins color="#14b8a6" /></div>
        </Card>
        <Card className="kpi">
          <div>
            <div className="label">{t("kpi_tokens")}</div>
            <div className="value ltr">{tokens(tok)}</div>
            <div className="note">{t("kpi_tokens_note")}</div>
          </div>
          <div className="ico" style={{ background: "#efe8ff" }}><Layers color="#7c4dff" /></div>
        </Card>
        <Card className="kpi">
          <div>
            <div className="label">{t("kpi_agents")}</div>
            <div className="value">{activeRuns.length}</div>
            <div className="note">מנוהלים על ידי המערכת</div>
          </div>
          <div className="ico" style={{ background: "#e6f1ff" }}><Users color="#3b82f6" /></div>
        </Card>
        <Card className="kpi alert">
          <div>
            <div className="label">{t("kpi_alerts")}</div>
            <div className="value">{alerts.length}</div>
            <div className="note">פתוחות</div>
          </div>
          <div className="ico" style={{ background: "#ffe4e6" }}><Bell color="#e11d48" /></div>
        </Card>
      </div>

      <div className="grid-main">
        <div className="col home-side">
          <div className="seg" role="tablist" aria-label="תצוגת צד">
            {sideTabs.map(([k, label]) => (
              <button key={k} role="tab" aria-selected={sideTab === k} className={`seg-btn ${sideTab === k ? "active" : ""}`} onClick={() => setSide(k)}>{label}</button>
            ))}
          </div>
          {sideTab === "plans" && <PlanUsage plans={plans} provider={provider} />}
          {sideTab === "cost" && <Card className="side-card" title={<><BarChart3 size={18} /> {t("cost_by_provider")} <small>(להמחשה: אומדן)</small></>}>
            {sum && sum.by_provider.length > 0 ? (
              <div className="bars">
                {PROVIDERS.map((p) => {
                  const ps = sum.by_provider.find((x) => x.provider === p);
                  const v = ps?.cost_known != null ? Number(ps.cost_known) : null;
                  return [
                    <div key={p + "l"}>{providerName[p]}</div>,
                    <div key={p + "b"} className="bar-track">
                      {v != null ? <div className="bar" style={{ width: `${Math.max(2, (v / maxCost) * 75)}%`, background: barColor[p] }} /> : null}
                      <span className="ltr" style={{ fontWeight: 600 }}>{v != null ? money(String(v)) : t("unknown")}</span>
                    </div>,
                  ];
                })}
              </div>
            ) : <Empty>{t("no_data")}</Empty>}
            <h3 style={{ marginTop: 14 }}><PieChart size={18} /> {t("monthly_budget")}</h3>
            {monthly ? (
              <>
                <div className="row space">
                  <strong style={{ fontSize: 24 }}>{monthly.percent != null ? `${Math.round(monthly.percent)}%` : "—"}</strong>
                  <div className="progress" style={{ flex: 1 }}><div style={{ width: `${Math.min(100, monthly.percent ?? 0)}%` }} /></div>
                </div>
                <div className="row space" style={{ marginTop: 8 }}>
                  <span className="pill demo ltr">{t("used")}: {money(monthly.spent_known, monthly.budget.currency)}</span>
                  <span className="ltr">{t("limit")} {money(monthly.budget.limit_amount, monthly.budget.currency)}</span>
                </div>
                {monthly.requests_without_cost > 0 && <div className="hint">{monthly.requests_without_cost} בקשות ללא עלות ידועה לא נכללו</div>}
              </>
            ) : (
              <Empty><button className="btn outline" onClick={() => go("budgets")}>הגדר תקציב חודשי</button></Empty>
            )}
          </Card>}
          {sideTab === "conn" && <Card className="side-card" title={<><Link size={18} /> חיבורים</>}>
            <div className="conn-list">
              {PROVIDERS.map((p) => {
                const acc = accounts.filter((a) => a.provider === p);
                const best = acc.find((a) => a.status === "connected") ?? acc[0];
                const n = sum?.by_provider.find((x) => x.provider === p)?.requests ?? 0;
                return (
                  <div key={p} className="conn-row">
                    <span className="row" style={{ gap: 8, fontWeight: 800 }}><ProviderGlyph p={p} size={20} /> {providerName[p]}</span>
                    {best ? <AccountStatus status={best.status} /> : <span className="badge bad">{t("not_connected")}</span>}
                    <span className="hint" style={{ margin: 0 }} data-testid={`counting-${p}`}
                      title={n === 0 && best?.status === "connected" ? "המפתח תקין, אבל שום שימוש לא נספר היום. חיבור מפתח לא מושך שימוש — צריך טלמטריה, gateway או ייבוא חיוב" : undefined}>
                      {n > 0 ? `נספרו היום ${n} בקשות` : "לא נספר שימוש היום"}
                    </span>
                    <button className="btn outline" style={{ padding: "3px 10px" }} onClick={() => go("accounts")}>{acc.length ? `${acc.length} חשבונות · ניהול` : t("connect_account")}</button>
                  </div>
                );
              })}
            </div>
          </Card>}
        </div>

        <Card
          className="home-activity"
          title={<><Activity size={18} color="#7c4dff" /> {t("live_activity")} <small title="לחיצה על שורה פותחת פרטים בלבד ואינה יוצרת ספירה נוספת">· לחיצה על שורה פותחת פרטים</small></>}
          extra={
            <button className="btn danger" onClick={stopAll} disabled={activeRuns.length === 0} title={activeRuns.length === 0 ? "אין פעילות מנוהלת פעילה" : undefined}>
              <Square size={15} /> {t("stop_managed")}
            </button>
          }
        >
          <div className="table-wrap" tabIndex={0} aria-label={t("live_activity")}>
            <table>
              <thead>
                <tr>
                  <th>{t("col_provider")}</th><th>שיחה / מנוי</th><th>טוקנים</th><th>{t("col_model")}</th><th>{t("col_project")} / {t("col_machine")}</th><th>{t("col_state")} / {t("col_action")}</th>
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && (
                  <tr><td colSpan={6}><Empty>{t("empty_activity")}</Empty></td></tr>
                )}
                {rows.map((r) => {
                  const run = r.parent_agent ? runs.find((x) => x.id === r.parent_agent) : undefined;
                  const managed = run && run.state === "running";
                  const partial = r.usage.input_total == null && r.cost_amount == null;
                  return (
                    <tr key={r.id} onClick={() => setSelected(r)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && setSelected(r)}>
                      <td><span className="row" style={{ gap: 6 }}><ProviderGlyph p={r.provider ?? ""} /> <strong>{providerName[r.provider ?? ""] ?? t("unknown")}</strong></span></td>
                      <td>
                        <div style={{ fontWeight: 600 }}>{r.session_name ?? <span className="muted">{r.session_id ? "שיחה ללא שם" : t("unknown")}</span>}</div>
                        <div className="hint ltr" style={{ margin: 0 }}>{r.account_label ?? (r.account_id ? `${r.account_id.slice(0, 8)}…` : "")}</div>
                      </td>
                      <td className="ltr">{tokens(r.usage.input_total != null && r.usage.output_total != null ? r.usage.input_total + r.usage.output_total : null)}</td>
                      <td><span className={r.model_reported ? "ltr" : ""}>{modelLabel(r, t("model_auto_unknown"), t("unknown"))}</span></td>
                      <td>
                        <div>{r.project ?? t("unknown")}</div>
                        <div className="hint" style={{ margin: 0 }}>{r.machine ?? t("unknown")}</div>
                      </td>
                      <td onClick={(e) => e.stopPropagation()}>
                        <div className="state-action">
                          {managed ? <StateBadge state="running" /> : <StateBadge state={partial ? "partial" : "completed"} />}
                          {managed ? (
                            <button className="btn danger" style={{ padding: "3px 12px" }} onClick={() => stopRun(run!.id)} title={t("stop_now_hint")}><Square size={13} /> {t("stop_now")}</button>
                          ) : (
                            <button className="btn ghost-muted" disabled title={t("no_control_reason")} style={{ padding: "3px 10px" }}>{t("no_control")}</button>
                          )}
                        </div>
                      </td>
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
        </Card>
      </div>

      {selected && <RequestDetails r={selected} onClose={() => setSelected(null)} />}
    </div>
  );
}
