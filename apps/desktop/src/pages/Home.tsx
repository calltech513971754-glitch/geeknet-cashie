import { Activity, Bell, ChevronDown, ChevronLeft, Coins, Layers, Pause, Pencil, PieChart, Square, Users } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { api, type ToolStatus } from "../api";
import { Card, Empty, Loading, Pager, ProviderGlyph, StateBadge, useDialog, useSize } from "../components/common";
import { agentName, cleanName, money, modelLabel, niceModel, stamp, startOfTodayIso, tokens } from "../format";
import { providerName, useT } from "../i18n";
import { biz } from "../bizApi";
import type { Account, AlertRow, BudgetStatus, ManagedRun, PlanAccountUsage, RequestRow, Summary } from "../types";
import { PlanUsage } from "../components/PlanUsage";
import { loadPicked, ProjectFilterButton, savePicked, type PickedProject } from "../components/ProjectFilterButton";
import { SplitPane } from "../components/SplitPane";
import { useSingleClick } from "../clickDelay";
import { useConvMenu } from "../components/ConvMenu";
import { RequestDetails } from "./RequestDetails";
import { FableWatch } from "../components/FableWatch";
import { RestoreNotice } from "../components/BackupRestore";
import { CTL_LABEL, controllable } from "../components/SessionControl";
import { convKey, groupBySession, groupModels, groupTotals, headRow, rowTokens, type ActivityGroup, type ConvInfo } from "../activityGroups";

const PROVIDERS = ["anthropic", "openai", "google", "xai"] as const;
// Heights in px; they must match .activity in styles.css.
const ROW_H = 44;
// The activity list is built from the most recent conversations: the newest requests, at most PER_CONV of each
// conversation, so one busy conversation can't push the others out.
const RECENT = 200;
const PER_CONV = 10;
const HEAD_H = 34;

/** One number of the day; a click opens the screen behind it. */
function Kpi({ label, value, note, icon, alert, onClick }: { label: string; value: string; note: string; icon: ReactNode; alert?: boolean; onClick: () => void }) {
  return (
    <button className={`card kpi ${alert ? "alert" : ""}`} onClick={onClick} title={note}>
      <span className="ico" aria-hidden>{icon}</span>
      <span className="kpi-text">
        <span className="label">{label}</span>
        <span className="value ltr">{value}</span>
        <span className="note">{note}</span>
      </span>
    </button>
  );
}

/** Every request there is was loaded: the list was not cut, and no conversation reached its cap. */
function allLoaded(rows: RequestRow[]): boolean {
  if (rows.length >= RECENT) return false;
  const n = new Map<string, number>();
  for (const r of rows) {
    const k = `${r.provider ?? ""}|${convKey(r)}`;
    const c = (n.get(k) ?? 0) + 1;
    if (c >= PER_CONV) return false;
    n.set(k, c);
  }
  return true;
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
  const [convs, setConvs] = useState<ConvInfo[]>([]);
  const [page, setPage] = useState(0);
  /** the activity table shows only these projects; everything else on the screen stays complete */
  const [picked, setPicked] = useState<PickedProject[]>(loadPicked);
  const project_ids = useMemo(() => picked.map((p) => p.id), [picked]);
  const [tools, setTools] = useState<ToolStatus[]>([]);
  const [box, size] = useSize<HTMLDivElement>();
  const [selected, setSelected] = useState<RequestRow | null>(null);
  const [open, setOpen] = useState<Set<string>>(new Set());
  const [renaming, setRenaming] = useState<ActivityGroup | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  // Result of a double-click / right-click "open conversation", shown big so it isn't missed.
  const [jumpMsg, setJumpMsg] = useState<string | null>(null);
  useEffect(() => { if (!jumpMsg) return; const t = window.setTimeout(() => setJumpMsg(null), 8000); return () => window.clearTimeout(t); }, [jumpMsg]);
  const [ctl, setCtl] = useState<Record<string, string>>({});
  const [telemetry, setTelemetry] = useState<{ needed: boolean; onlyHook: boolean; conflict: boolean; tokenOk: boolean } | null>(null);
  const [telemetryErr, setTelemetryErr] = useState<string | null>(null);

  const asked = useRef("");
  const load = useCallback(async () => {
    const mine = `${provider}|${project_ids}`;
    asked.current = mine;
    const since = startOfTodayIso();
    const [s, r, ru, b, a, ac, pl] = await Promise.all([
      api.summary(since),
      api.listRequests({ provider: provider ?? undefined, limit: RECENT, per_session: PER_CONV, project_ids }),
      api.listRuns(),
      api.budgetStatus(),
      api.listAlerts(false),
      api.listAccounts(),
      api.planUsage().catch(() => [] as PlanAccountUsage[]),
    ]);
    if (mine !== asked.current) return; // another provider or project was chosen while this was on its way
    setSum(s); setRows(r); setRuns(ru); setBudgets(b); setAlerts(a); setAccounts(ac); setPlans(pl);
    // full totals per conversation; not waited for, the list is useful without them
    if (!allLoaded(r)) biz.conversations({ provider, project_ids, limit: 500 }).then((c) => setConvs(c.items)).catch(() => setConvs([]));
  }, [provider, project_ids]);

  useEffect(() => { load().catch((e) => setMsg(String(e))); }, [load, refreshKey]);
  const loadCtl = useCallback(() => {
    api.sessionControls().then((c) => setCtl(Object.fromEntries(c.sessions.map((s) => [s.session_id, s.state])))).catch(() => setCtl({}));
  }, []);
  useEffect(loadCtl, [loadCtl, refreshKey]);
  useEffect(() => setPage(0), [provider, project_ids]);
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

  const ready = sum !== null; // before the first answer nothing is known, so nothing may read as 0
  const ps = provider ? sum?.by_provider.find((p) => p.provider === provider) : null;
  const reqToday = provider ? ps?.requests ?? 0 : sum?.requests ?? 0;
  // nothing was observed today: a counted zero, not an unknown value (unknown stays "—")
  const cost = sum && reqToday === 0 ? "0" : provider ? ps?.cost_known ?? null : sum?.cost_known ?? null;
  const tok = sum && reqToday === 0 ? 0 : provider ? ps?.tokens_known ?? null : sum?.tokens_known ?? null;
  const missingCost = provider ? ps?.requests_without_cost ?? 0 : sum?.requests_without_cost ?? 0;
  const activeRuns = runs.filter((r) => r.state === "running" && (!provider || r.provider === provider));
  const monthly = budgets.find((b) => b.budget.period === "month");
  // as many rows as fit the window; the rest is on the next pages (no scrollbar)
  // one line per session; an opened session lists its requests under it
  const groups = groupBySession(rows);
  const totalsOf = (g: ActivityGroup) => groupTotals(g, convs, allLoaded(rows));
  const lines: { g: ActivityGroup; r?: RequestRow }[] = [];
  for (const g of groups) {
    lines.push({ g });
    if (g.rows.length > 1 && open.has(g.key)) for (const r of g.rows) lines.push({ g, r });
  }
  const perPage = size ? Math.max(1, Math.floor((size.h - HEAD_H) / ROW_H)) : Math.max(1, lines.length);
  const pages = Math.max(1, Math.ceil(lines.length / perPage));
  const at = Math.min(page, pages - 1);
  const shown = lines.slice(at * perPage, (at + 1) * perPage);
  // Double-click on a conversation name jumps to its window; the link is built in Rust.
  const click = useSingleClick();
  const menu = useConvMenu();
  const jump = (x: RequestRow) => {
    click.cancel();
    if (!x.provider) { setJumpMsg("ספק השיחה לא ידוע, ולכן אין לאן לקפוץ"); return; }
    biz.openConversation(x.provider, x.session_id, x.channel).then((exact) => setJumpMsg(biz.openedText(exact))).catch((e) => setJumpMsg(String(e)));
  };
  const toggle = (k: string) => setOpen((o) => { const n = new Set(o); if (n.has(k)) n.delete(k); else n.add(k); return n; });
  const actionCol = activeRuns.length > 0 || shown.some(({ g, r }) => controllable(r ?? headRow(g)));

  const stopRun = async (id: string) => {
    try { setMsg(`עצירה: ${await api.stopRunNow(id)} — נעצר מייד מקומית; אין אישור מהספק שהחיוב נעצר`); } catch (e) { setMsg(String(e)); }
    load();
  };
  const stopAll = async () => {
    try { setMsg(`פעילויות מנוהלות שנעצרו (מקומית): ${await api.stopAllManaged()}`); } catch (e) { setMsg(String(e)); }
    load();
  };

  return (
    <div className="home">
      <RestoreNotice />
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
      {jumpMsg && <div className="banner demo" role="alert" data-testid="jump-msg">{jumpMsg}</div>}
      {(!provider || provider === "anthropic") && <FableWatch compact />}
      <div className="kpis">
        <Kpi label={t("kpi_cost")} value={ready ? money(cost) : "…"} note={!ready ? "טוען…" : `${sum && reqToday === 0 ? "לא נספרו בקשות היום" : cost == null ? t("unknown") : t("kpi_cost_note")}${missingCost > 0 ? ` · ${missingCost} ללא עלות` : ""}`} icon={<Coins size={18} />} onClick={() => go("reports")} />
        <Kpi label={t("kpi_tokens")} value={ready ? tokens(tok) : "…"} note={!ready ? "טוען…" : sum && reqToday === 0 ? "לא נספרו בקשות היום" : t("kpi_tokens_note")} icon={<Layers size={18} />} onClick={() => go("reports")} />
        <Kpi label={t("monthly_budget")} value={monthly?.percent != null ? `${Math.round(monthly.percent)}%` : monthly ? "—" : ready ? "אין" : "…"}
          note={monthly ? `${money(monthly.spent_known, monthly.budget.currency)} ${t("limit")} ${money(monthly.budget.limit_amount, monthly.budget.currency)}${monthly.requests_without_cost > 0 ? ` · ${monthly.requests_without_cost} ללא עלות` : ""}` : ready ? "לא הוגדר תקציב · לחץ להגדרה" : "טוען…"}
          icon={<PieChart size={18} />} alert={(monthly?.percent ?? 0) >= 100} onClick={() => go("budgets")} />
        <Kpi label={t("kpi_agents")} value={ready ? String(activeRuns.length) : "…"} note="מנוהלים על ידי המערכת" icon={<Users size={18} />} onClick={() => go("agents")} />
        <Kpi label={t("kpi_alerts")} value={ready ? String(alerts.length) : "…"} note={alerts[0] ? `${alerts[0].title} · ${alerts[0].evidence}` : ready ? "אין התראות פתוחות" : "טוען…"} icon={<Bell size={18} />} alert={alerts.length > 0} onClick={() => go("alerts")} />
      </div>

      <SplitPane
        className="home-main"
        storageKey="homeSplit"
        defaultRatio={1 / 2.2}
        labels={{ divider: "גרור כדי להרחיב או לצמצם את העמודות (חצים במקלדת, לחיצה כפולה לאיפוס)", swap: "החלף צדדים בין העמודות" }}
        first={<PlanUsage plans={plans} provider={provider} loading={!ready} onChanged={() => api.planUsage().then(setPlans).catch(() => {})} />}
        second={<Card
          className="fit-card activity"
          title={<><Activity size={18} aria-hidden /> {t("live_activity")}</>}
          extra={<><ProjectFilterButton value={picked} onChange={(v) => { savePicked(v); setPicked(v); }} />{activeRuns.length > 0 && <button className="btn danger" onClick={stopAll}><Square size={15} /> {t("stop_managed")}</button>}</>}
        >
          <div className="fit" ref={box} aria-label={t("live_activity")}>
            <table>
              <thead>
                <tr>
                  <th className="c-time">שעה</th><th>שיחה / מנוי</th><th className="c-model">{t("col_model")}</th><th className="c-tok">טוקנים</th><th className="c-proj">{t("col_project")}</th><th className="c-state">{t("col_state")}</th>{actionCol && <th className="c-act"><span className="btn-text">{t("col_action")}</span></th>}
                </tr>
              </thead>
              <tbody>
                {rows.length === 0 && (
                  <tr><td colSpan={7}>{ready ? <Empty>{picked.length ? "אין פעילות בפרויקטים שנבחרו" : t("empty_activity")}</Empty> : <Loading />}</td></tr>
                )}
                {shown.map(({ g, r: child }) => {
                  const single = g.rows.length === 1;
                  const r = child ?? headRow(g);
                  const many = !child && !single;
                  const expanded = open.has(g.key);
                  const runOf = (x: RequestRow) => (x.parent_agent ? runs.find((y) => y.id === x.parent_agent) : undefined);
                  const managedRow = (x: RequestRow) => runOf(x)?.state === "running";
                  const run = many ? g.rows.map(runOf).find((x) => x?.state === "running") : runOf(r);
                  const managed = run?.state === "running" || (many && g.rows.some(managedRow));
                  const partial = many ? g.rows.some((x) => x.usage.input_total == null && x.cost_amount == null) : r.usage.input_total == null && r.cost_amount == null;
                  const label = (x: RequestRow) => modelLabel(x, t("model_auto_unknown"), t("unknown"));
                  const nice = (x: RequestRow) => niceModel(label(x));
                  const model = many ? groupModels(g, label) : label(r);
                  // narrow column: the most used model, and how many others took part
                  const modelShort = many ? groupModels(g, nice, true).replace(/ ×\d+/, "") : nice(r);
                  const name = cleanName(r.session_name);
                  const project = r.project_label ?? r.project;
                  const held = r.session_id && ctl[r.session_id] && ctl[r.session_id] !== "stop" ? CTL_LABEL[ctl[r.session_id]] : null;
                  const sum = totalsOf(g);
                  const tk = child ? { total: rowTokens(r), partial: false } : sum.tokens;
                  const counted = sum.full ? `${sum.requests.toLocaleString("en-US")} בקשות` : `${sum.requests} הבקשות האחרונות`;
                  const onRow = () => (many ? toggle(g.key) : setSelected(r));
                  return (
                    <tr key={child ? `${g.key}/${r.id}` : g.key} className={child ? "sub-row" : many ? "group-row" : undefined} onClick={() => click.later(onRow)} tabIndex={0}
                      onMouseDown={(e) => { if (e.detail > 1) e.preventDefault(); }} onDoubleClick={(e) => { if (!(e.target as HTMLElement).closest("button")) jump(r); }} onContextMenu={menu.onContextMenu(() => jump(r))}
                      title={many ? (expanded ? "לחץ לסגירת הפירוט" : sum.requests > g.rows.length ? `לחץ לפירוט ${g.rows.length} הבקשות האחרונות` : `לחץ לפירוט ${g.rows.length} הבקשות`) : !child && sum.requests > 1 ? "לחץ לפרטי הבקשה האחרונה" : "לחץ לפרטים"}
                      aria-expanded={many ? expanded : undefined} onKeyDown={(e) => e.key === "Enter" && onRow()}>
                      <td className="muted" title={!child && sum.requests > 1 ? `${stamp(sum.start)} – ${stamp(g.rows[0].first_seen_at)}` : undefined}>{stamp(r.first_seen_at)}</td>
                      <td>
                        {child ? (
                          <div className="conv sub"><span className="muted">↳ בקשה {g.rows.indexOf(r) < 0 ? "" : sum.requests - g.rows.indexOf(r)}</span></div>
                        ) : (
                          <div className="conv">
                            {many ? (expanded ? <ChevronDown size={15} className="chev" aria-hidden /> : <ChevronLeft size={15} className="chev rtl-way" aria-hidden />) : null}
                            <ProviderGlyph p={r.provider ?? ""} />
                            <div>
                              <div className="conv-name" dir="auto" data-testid="conv-name" title={name ?? (r.session_id ? fallbackTitle(r, sum.start) : undefined)}>
                                {held && <span className="badge nodot count narrow-only">{held}</span>}
                                <bdi>{name ?? (r.session_id ? fallbackTitle(r, sum.start) : providerName[r.provider ?? ""] ?? t("unknown"))}</bdi>
                                {many && new Set(g.rows.map(convKey)).size > 1 && <span className="hint" title="שיחות שמיזגת"> · מוזג</span>}
                              </div>
                              <div className="hint" title={[r.agent, r.account_label ?? r.account_id].filter(Boolean).join(" · ") || undefined}>
                                {(many || sum.requests > 1) && <span data-testid="conv-count">{counted} · </span>}
                                <span className="tiny-only"><bdi>{modelShort}</bdi> · </span>
                                {project && name && <span className="narrow-only"><bdi>{project}</bdi> · </span>}
                                <bdi>{agentName(r.agent)}</bdi>{r.account_label ? <> · <bdi>{r.account_label}</bdi></> : null}
                              </div>
                            </div>
                            <button className="btn icon-only rename" aria-label="שינוי שם ומיזוג שיחה" title="שינוי שם לשיחה ולפרויקט, מיזוג עם שיחה אחרת" onClick={(e) => { e.stopPropagation(); setRenaming(g); }}><Pencil size={13} /></button>
                          </div>
                        )}
                      </td>
                      <td className="c-model" dir="auto" title={model}><bdi>{modelShort}</bdi></td>
                      <td className="ltr" title={!child && !sum.full ? `נספרו רק הבקשות האחרונות של השיחה` : tk.partial ? "חלק מהבקשות בלי ספירת טוקנים" : undefined}><strong>{tokens(tk.total)}</strong>{tk.total != null && (tk.partial || (!child && !sum.full)) ? "+" : ""}</td>
                      <td className="c-proj" title={`${project ? `${t("col_project")}: ${project}${r.project_label && r.project ? ` (${r.project})` : ""} · ` : ""}${t("col_machine")}: ${r.machine ?? t("unknown")}`}>{child ? "" : project ? <bdi>{project}</bdi> : <span className="muted">{t("unknown")}</span>}</td>
                      <td className="c-state">{held ? <span className="badge" title="לחץ על השורה לשליטה בשיחה">{held}</span> : managed ? <StateBadge state="running" /> : <StateBadge state={partial ? "partial" : "completed"} />}</td>
                      {actionCol && <td className="c-act" onClick={(e) => e.stopPropagation()}>
                        {managed && run ? (
                          <button className="btn danger" onClick={() => stopRun(run.id)} title={t("stop_now_hint")}><Square size={13} /><span className="btn-text"> {t("stop")}</span></button>
                        ) : controllable(r) && !child ? (
                          <button className="btn" onClick={() => setSelected(r)} title="שליטה: עצור, השהה או העבר את השיחה לסשן חדש" aria-label="שליטה בשיחה"><Pause size={13} /><span className="btn-text"> שליטה</span></button>
                        ) : (
                          <button className="btn ghost-muted" disabled title={t("no_control_reason")}><span className="btn-text">{t("no_control")}</span></button>
                        )}
                      </td>}
                    </tr>
                  );
                })}
              </tbody>
            </table>
          </div>
          <Pager page={at} pages={pages} label={`${at * perPage + 1}–${Math.min(lines.length, (at + 1) * perPage)} מתוך ${lines.length}`} onPage={setPage} />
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
                <span className="hint" data-testid={`counting-${p}`}>{!ready ? "טוען…" : n > 0 ? `נספרו היום ${n} בקשות` : geminiApp ? "האפליקציה למחשב לא ניתנת למדידה" : linked ? "נספר בעבר, היום עוד לא" : silent ? "התוסף עוד לא שלח נתונים" : web ? "לספירה באתר: התקן תוסף דפדפן" : keyOk ? "מפתח תקין, לא נספר שימוש היום" : "לא נספר שימוש היום"}</span>
              </span>
              <span className={`dot-state ${n > 0 ? "ok" : keyOk || linked ? "warn" : ""}`} aria-hidden />
              <strong className="ltr">{n > 0 ? money(ps?.cost_known ?? null) : ""}</strong>
            </button>
          );
        })}
      </div>

      {selected && <RequestDetails r={selected} onClose={() => setSelected(null)} onChange={loadCtl} />}
      {menu.node}
      {renaming && <RenameDialog g={renaming} groups={groups} startOf={(g) => totalsOf(g).start} onClose={() => setRenaming(null)} onSaved={(m) => { setRenaming(null); setMsg(m); load().catch((e) => setMsg(String(e))); }} />}
    </div>
  );
}

/** Rename the conversation and/or the project of an activity line. Stored as a manual name,
 * so names detected later never overwrite it; the detected folder stays for mappings. */
function RenameDialog({ g, groups, startOf, onClose, onSaved }: { g: ActivityGroup; groups: ActivityGroup[]; startOf: (g: ActivityGroup) => string; onClose: () => void; onSaved: (m: string) => void }) {
  const box = useDialog(onClose);
  const r = headRow(g);
  const key = convKey(r);
  const [conv, setConv] = useState(cleanName(r.session_name) ?? "");
  const [proj, setProj] = useState(r.project_label ?? "");
  const [into, setInto] = useState("");
  const [err, setErr] = useState<string | null>(null);
  // other conversations of the same provider on screen, to merge this one into
  const others = groups.filter((x) => x !== g && x.rows[0].provider === r.provider);
  const merged = [...new Set(g.rows.map(convKey))].filter((k) => k !== key);
  const nameOf = (x: ActivityGroup) => { const h = headRow(x); return `${cleanName(h.session_name) ?? (h.session_id ? fallbackTitle(h, startOf(x)) : "ללא שם")} · ${stamp(h.first_seen_at)}`; };
  const save = async () => {
    try {
      if (conv.trim() !== (cleanName(r.session_name) ?? "")) await api.renameSession(r.provider, key, conv.trim() || null);
      if (r.project && proj.trim() !== (r.project_label ?? "")) await api.setProjectAlias(r.project, proj.trim() || null);
      if (into === "split") for (const k of new Set(g.rows.map(convKey))) await api.linkConversation(r.provider, k, null);
      else if (into) {
        const target = groups.find((x) => x.key === into);
        if (target) for (const k of [key, ...merged]) await api.linkConversation(r.provider, k, target.rows[0].group_key ?? convKey(headRow(target)));
      }
      onSaved(into === "split" ? "השיחות הופרדו" : into ? "השיחות מוזגו לשורה אחת" : "השם נשמר. שם שנתת לא יוחלף בשם שמזוהה אוטומטית");
    } catch (e) { setErr(String(e)); }
  };
  return (
    <div className="drawer-bg" onClick={onClose}>
      <div ref={box} role="dialog" aria-modal="true" aria-label="שינוי שם ומיזוג" onClick={(e) => e.stopPropagation()} className="drawer small-window">
        <Card title="שינוי שם ומיזוג" extra={<button className="btn" onClick={onClose}>סגירה</button>}>
          <form className="rename-form" onSubmit={(e) => { e.preventDefault(); save(); }}>
            <label>שם השיחה<input autoFocus value={conv} maxLength={120} onChange={(e) => setConv(e.target.value)} placeholder={r.session_id ? fallbackTitle(r, startOf(g)) : providerName[r.provider ?? ""] ?? "שיחה"} /></label>
            {r.project && <label>שם הפרויקט<input value={proj} maxLength={120} onChange={(e) => setProj(e.target.value)} placeholder={r.project} />
              <span className="hint">התיקייה שזוהתה: <bdi>{r.project}</bdi></span></label>}
            {(others.length > 0 || merged.length > 0) && <label>מיזוג שיחות
              <select value={into} onChange={(e) => setInto(e.target.value)}>
                <option value="">ללא שינוי</option>
                {merged.length > 0 && <option value="split">הפרד את {merged.length + 1} השיחות שמוזגו</option>}
                {others.map((x) => <option key={x.key} value={x.key}>צרף אל: {nameOf(x)}</option>)}
              </select>
              <span className="hint">מיזוג משנה רק את התצוגה. השימוש והעלות לא משתנים.</span></label>}
            <p className="hint">שדה שם ריק מחזיר את השם שזוהה אוטומטית.</p>
            {err && <div className="banner demo" role="alert">{err}</div>}
            <div className="row" style={{ gap: 8 }}><button className="btn primary" type="submit">שמור</button><button className="btn" type="button" onClick={onClose}>ביטול</button></div>
          </form>
        </Card>
      </div>
    </div>
  );
}

/** A conversation without a name: "project (or provider) · when it started". Never "untitled"; the id is in the details. */
function fallbackTitle(r: RequestRow, start: string) {
  return `${r.project_label ?? r.project ?? providerName[r.provider ?? ""] ?? "שיחה"} · ${stamp(start)}`;
}
