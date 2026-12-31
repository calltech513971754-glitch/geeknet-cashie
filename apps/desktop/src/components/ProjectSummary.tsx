// What the AI work of a project cost, from every account and tool together. The conversations are chosen automatically
// (by their project or their folder) and can be changed by hand. Real API money and the estimate for subscription work
// stay apart; the one figure for both appears only under its own name, with the two parts beside it.
import { Calculator, Copy, FileDown, FolderOpen, Search, SlidersHorizontal, Undo2, X } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { biz, type BizProject, type Conversation, type ConversationCost, type CostRow, type ProjectColumn, type ProjectCosts, type ProjectPart, type ProjectSort, type ProjectView } from "../bizApi";
import { stamp } from "../format";
import {
  accountOf, cellText, choiceHe, columnHe, columnOrder, NONE, partHe, partOrder, partRows, periodDays, periodHe, periodText, projectLabel, rowName, shownColumns, sortHe, sortRows, summaryTable, summaryText,
  toolLabel, UNKNOWN, type Period,
} from "../projectSum";
import { Loading, Pager, Parts, ProviderGlyph, useDialog } from "./common";
import { ProjectPicker } from "./ProjectPicker";

const PER_PAGE = 20;
const defaultView: ProjectView = { parts: ["tool", "account", "month", "conversation"], columns: ["requests", "tokens", "api_usd", "estimate_usd"], sort: "value" };
const clean = (e: unknown) => String(e).replace(/^Error:\s*/, "");
const Words = ({ v }: { v: string }) => (v === UNKNOWN || v === NONE ? <span className="muted">{v}</span> : <bdi className="ltr">{v}</bdi>);

export function ProjectSummary({ projects: first = [], onClose }: { projects?: number[]; onClose: () => void }) {
  const [ids, setIds] = useState<number[]>(first);
  const [period, setPeriod] = useState<Period>({ kind: "all", from: "", to: "" });
  const [list, setList] = useState<BizProject[]>([]);
  const [unmapped, setUnmapped] = useState<[string, number][]>([]);
  const [view, setView] = useState<ProjectView | null>(null);
  /** the numbers, and the question they answer: they never stand under another project or period */
  const [got, setGot] = useState<{ q: string; costs: ProjectCosts } | null>(null);
  const [panel, setPanel] = useState<"projects" | "view" | "folders" | null>(first.length ? null : "projects");
  const [target, setTarget] = useState<number | null>(null);
  const [ask, setAsk] = useState(false);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const box = useDialog(onClose);
  const latest = useRef("");

  const days = periodDays(period);
  const question = JSON.stringify([ids, days.from, days.to]);
  const load = useCallback(async () => {
    const [project_ids, from, to] = JSON.parse(question) as [number[], string | null, string | null];
    latest.current = question;
    if (!project_ids.length) return;
    try {
      const costs = await biz.projectCosts({ project_ids, from, to });
      if (latest.current === question) { setGot({ q: question, costs }); setErr(null); }
    } catch (e) { if (latest.current === question) setErr(clean(e)); }
  }, [question]);
  useEffect(() => { if (!days.error) void load(); }, [load, days.error]);
  const loadProjects = useCallback(() => biz.overview().then((o) => { setList(o.projects); setUnmapped(o.unmapped_folders); }).catch((e) => setErr(clean(e))), []);
  useEffect(() => { void loadProjects(); biz.projectView().then(setView).catch(() => setView(defaultView)); }, [loadProjects]);

  const chosen = ids.map((id) => list.find((p) => p.id === id)).filter((p): p is BizProject => !!p);
  const names = ids.map((id) => { const p = list.find((x) => x.id === id); return p ? projectLabel(p) : `פרויקט ${id}`; });
  // where a folder or a conversation from elsewhere goes: with several projects it has to be said
  const to = ids.length === 1 ? ids[0] : target != null && ids.includes(target) ? target : null;
  const costs = ids.length && !days.error && got?.q === question ? got.costs : null;
  const v = view ?? defaultView;
  const cols = shownColumns(v);

  const change = (next: Partial<ProjectView>) => {
    const n = { ...v, ...next };
    setView(n);
    biz.saveProjectView(n).catch((e) => setErr(clean(e)));
  };
  /** One change at a time; the numbers are counted again after it. The ticks are not disabled meanwhile, so the keyboard keeps its place. */
  const act = async (f: () => Promise<unknown>, ok: string, folders = false) => {
    if (busy) return;
    setBusy(true); setMsg(null); setErr(null);
    try { await f(); if (folders) await loadProjects(); await load(); setMsg(ok); } catch (e) { setErr(clean(e)); }
    setBusy(false);
  };
  const choose = (list: string[], on: boolean) => {
    // from elsewhere with several projects: into the one that was named
    const into = on && to != null && !costs?.by_conversation.some((c) => list.includes(c.key)) ? [to] : ids;
    return act(() => biz.chooseProjectConversations(into, list, on), on ? (list.length > 1 ? "השיחות נכנסו לסיכום" : "השיחה נכנסה לסיכום") : list.length > 1 ? "השיחות הוצאו מהסיכום" : "השיחה הוצאה מהסיכום");
  };
  const byHand = { added: costs?.by_conversation.filter((c) => c.choice === "added").length ?? 0, removed: costs?.by_conversation.filter((c) => c.choice === "removed").length ?? 0 };
  const copy = async () => {
    if (!costs) return;
    try { await navigator.clipboard.writeText(summaryText(names, periodText(period), costs, v)); setErr(null); setMsg("הסיכום הועתק"); } catch { setErr("ההעתקה לא הצליחה"); }
  };
  const csv = async () => {
    if (!costs) return;
    const t = summaryTable(names, periodText(period), costs, v);
    try { const path = await biz.exportProjectCsv(t.headers, t.rows); setErr(null); setMsg(`הקובץ נשמר: ${path}`); } catch (e) { setErr(clean(e)); }
  };
  const flip = (p: typeof panel) => setPanel(panel === p ? null : p);
  const pressed = (p: typeof panel) => ({ "aria-expanded": panel === p, className: "btn", onClick: () => flip(p) });
  const total = costs?.total ?? null;
  const targetPick = ids.length > 1 && (
    <label className="row" style={{ gap: 6 }}>לאיזה פרויקט <select value={to ?? ""} onChange={(e) => setTarget(e.target.value ? Number(e.target.value) : null)}>
      <option value="">בחירת פרויקט</option>
      {chosen.map((p) => <option key={p.id} value={p.id}>{projectLabel(p)}</option>)}
    </select></label>
  );

  return createPortal(
    <div className="drawer-bg" onClick={onClose}>
      <div ref={box} className="card drawer ps-dialog" role="dialog" aria-modal="true" aria-label="סיכום פרויקט" onClick={(e) => e.stopPropagation()} data-testid="project-summary">
        <div className="ps-bar">
          <h3><Calculator size={18} aria-hidden /> {ids.length > 1 ? `סיכום ${ids.length} פרויקטים` : "סיכום פרויקט"}</h3>
          <button className="btn icon-only end" aria-label="סגירת הסיכום" title="סגירה" onClick={onClose}><X size={16} aria-hidden /></button>
        </div>
        <div className="ps-bar">
          {ids.length > 0 && <div className="chips" role="group" aria-label="הפרויקטים בסיכום">
            {ids.map((id, i) => <button key={id} className="btn chip-x" aria-label={`הסרה מהסיכום: ${names[i]}`} title="הסרה מהסיכום" onClick={() => setIds(ids.filter((x) => x !== id))}><span><Parts text={names[i]} /></span><X size={14} aria-hidden /></button>)}
          </div>}
          <button type="button" {...pressed("projects")}>{ids.length ? "שינוי הפרויקטים" : "בחירת פרויקטים"}</button>
          <label className="row" style={{ gap: 6 }}>תקופה <select value={period.kind} onChange={(e) => setPeriod({ ...period, kind: e.target.value as Period["kind"] })}>
            {(Object.keys(periodHe) as Period["kind"][]).map((k) => <option key={k} value={k}>{periodHe[k]}</option>)}
          </select></label>
          {period.kind === "custom" && <span className="filter-dates">
            <label>מתאריך <input type="date" value={period.from} onChange={(e) => setPeriod({ ...period, from: e.target.value })} /></label>
            <label>עד תאריך <input type="date" value={period.to} aria-invalid={days.error ? true : undefined} aria-describedby={days.error ? "ps-dates-err" : undefined} onChange={(e) => setPeriod({ ...period, to: e.target.value })} /></label>
          </span>}
          <button type="button" {...pressed("view")}><SlidersHorizontal size={14} aria-hidden /> מה מציגים</button>
          {ids.length > 0 && <button type="button" {...pressed("folders")}><FolderOpen size={14} aria-hidden /> תיקיות</button>}
        </div>
        {days.error && <p id="ps-dates-err" className="err" role="alert">{days.error}</p>}
        {panel === "projects" && <div className="ps-box"><ProjectPicker projects={list} value={ids} onChange={(x) => setIds(x.slice(0, 100))} /></div>}
        {panel === "view" && <ViewPanel view={v} change={change} />}
        {panel === "folders" && ids.length > 0 && <Folders projects={chosen} unmapped={unmapped} to={to} target={targetPick} busy={busy}
          map={(f) => to != null && act(() => biz.mapProject(to, "folder", f), `התיקייה ${f} שויכה לפרויקט`, true)} unmap={(f) => act(() => biz.unmapProject("folder", f), `השיוך של התיקייה ${f} בוטל`, true)} />}

        {!ids.length ? <p className="hint">בוחרים פרויקט אחד או כמה, והסיכום מופיע כאן.</p> : !costs ? (err || days.error ? null : <Loading />) : (
          <>
            {total ? <Totals t={total} /> : <p className="hint" data-testid="ps-empty">{period.kind === "all" ? "עוד אין פעילות בפרויקט. משייכים אליו תיקייה, או מוסיפים שיחה למטה." : "אין פעילות בתקופה הזאת."}</p>}
            {(byHand.added > 0 || byHand.removed > 0) && (
              <div className="ps-bar" data-testid="ps-by-hand">
                <span>{[byHand.added ? `נוספו ביד: ${byHand.added}` : null, byHand.removed ? `הוצאו ביד: ${byHand.removed}` : null].filter(Boolean).join(" · ")}</span>
                {ask
                  ? <><span>לבטל את כל השינויים שנעשו ביד?</span><button className="btn danger" disabled={busy} onClick={() => { setAsk(false); void act(async () => { for (const p of ids) await biz.saveProjectRules(p, { include: [], exclude: [] }); }, "הבחירה חזרה להיות אוטומטית"); }}>ביטול השינויים</button><button className="btn" onClick={() => setAsk(false)}>השארת השינויים</button></>
                  : <button className="btn" onClick={() => setAsk(true)}><Undo2 size={14} aria-hidden /> חזרה לבחירה האוטומטית</button>}
              </div>
            )}
            {total && partOrder.filter((p) => p !== "conversation" && v.parts.includes(p)).map((p) => <Part key={p} part={p} rows={sortRows(p, partRows(costs, p), v.sort)} cols={cols} />)}
            {v.parts.includes("conversation") && <ConversationPart key={question} rows={sortRows("conversation", costs.by_conversation, v.sort)} cols={cols} busy={busy} choose={choose} to={to} target={targetPick} />}
          </>
        )}
        {msg && <p role="status">{msg}</p>}
        {err && <div className="err" role="alert">{err}</div>}
        <div className="ps-foot">
          <button className="btn primary" onClick={onClose}>סגירה</button>
          <button className="btn" disabled={!costs} onClick={copy}><Copy size={14} aria-hidden /> העתקה כטקסט</button>
          <button className="btn" disabled={!total} onClick={csv}><FileDown size={14} aria-hidden /> ייצוא לקובץ CSV</button>
        </div>
      </div>
    </div>,
    document.body,
  );
}

function Totals({ t }: { t: CostRow }) {
  const s = t.sum;
  const ils = (k: "api_ils" | "estimate_ils", cost: string | null) => cost != null && <span className="hint">{t[k] == null ? "בשקלים: לא ידוע, חסר שער" : <bdi className="ltr">{cellText(t, k)}</bdi>}</span>;
  return (
    <>
      <div className="sum-totals ps-totals" data-testid="ps-totals">
        <div><span className="hint">עלות API אמיתית</span><strong><Words v={cellText(t, "api_usd")} /></strong>{ils("api_ils", s.api_usd)}</div>
        <div><span className="hint">אומדן לשימוש במנוי</span><strong><Words v={cellText(t, "estimate_usd")} /></strong>{ils("estimate_ils", s.estimate_usd)}</div>
        {s.api_usd != null && s.estimate_usd != null && <div><span className="hint">שווי לפי מחירי API</span><strong><Words v={cellText(t, "value_usd")} /></strong><span className="hint"><bdi className="ltr">{cellText(t, "api_usd")}</bdi> אמיתי, <bdi className="ltr">{cellText(t, "estimate_usd")}</bdi> אומדן</span></div>}
        <div><span className="hint">טוקנים</span><strong><Words v={cellText(t, "tokens")} /></strong></div>
        <div><span className="hint">בקשות</span><strong>{cellText(t, "requests")}</strong></div>
      </div>
      <p className="hint">האומדן הוא מה שאותו שימוש היה עולה במחירי API. במנוי חודשי הוא כלול במחיר המנוי, ולכן הוא לא חיוב נוסף ולא מתווסף לעלות האמיתית.</p>
      {(s.requests_without_cost > 0 || s.requests_without_tokens > 0) && <p className="hint">{[s.requests_without_cost > 0 ? `בקשות בלי מחיר ידוע: ${s.requests_without_cost.toLocaleString("en-US")}` : null, s.requests_without_tokens > 0 ? `בקשות בלי ספירת טוקנים: ${s.requests_without_tokens.toLocaleString("en-US")}` : null].filter(Boolean).join(" · ")}. הנתון החסר לא נכלל בסכום.</p>}
    </>
  );
}

function ViewPanel({ view, change }: { view: ProjectView; change: (v: Partial<ProjectView>) => void }) {
  const flip = <T extends string>(l: T[], x: T) => (l.includes(x) ? l.filter((y) => y !== x) : [...l, x]);
  const part = (c: ProjectColumn) => (c === "api_usd" || c === "estimate_usd") && view.columns.includes("value_usd");
  return (
    <div className="ps-box">
      <fieldset className="ps-choices"><legend>פירוטים</legend>
        {partOrder.map((p) => <label key={p}><input type="checkbox" checked={view.parts.includes(p)} onChange={() => change({ parts: flip(view.parts, p) })} />{partHe[p]}</label>)}
      </fieldset>
      <fieldset className="ps-choices"><legend>עמודות</legend>
        {columnOrder.map((c) => <label key={c} title={part(c) ? "מוצג תמיד ליד השווי לפי מחירי API" : undefined}><input type="checkbox" disabled={part(c)} checked={part(c) || view.columns.includes(c)} onChange={() => change({ columns: flip(view.columns, c) })} />{columnHe[c]}</label>)}
      </fieldset>
      <label className="row" style={{ gap: 6 }}>סדר השורות <select value={view.sort} onChange={(e) => change({ sort: e.target.value as ProjectSort })}>
        {(Object.keys(sortHe) as ProjectSort[]).map((s) => <option key={s} value={s}>{sortHe[s]}</option>)}
      </select></label>
      <p className="hint">הבחירה נשמרת לפעם הבאה, וגם ההעתקה וקובץ ה־CSV לפיה.</p>
    </div>
  );
}

function Folders({ projects, unmapped, to, target, busy, map, unmap }: { projects: BizProject[]; unmapped: [string, number][]; to: number | null; target: ReactNode; busy: boolean; map: (f: string) => void; unmap: (f: string) => void }) {
  const [q, setQ] = useState("");
  const n = q.trim().toLowerCase();
  const mine = projects.flatMap((p) => p.mappings.filter(([k]) => k === "folder").map(([, f]) => ({ f, p })));
  // folders that sound like the project come first; nothing is assigned without a click
  const like = (f: string) => projects.some((p) => [p.name, p.client_name].some((x) => x.trim().length > 2 && (f.toLowerCase().includes(x.trim().toLowerCase()) || x.trim().toLowerCase().includes(f.toLowerCase()))));
  const all = unmapped.filter(([f]) => !n || f.toLowerCase().includes(n)).sort((a, b) => Number(like(b[0])) - Number(like(a[0])) || b[1] - a[1]);
  return (
    <div className="ps-box" data-testid="ps-folders">
      <div className="pick"><span className="pick-title">תיקיות הפרויקט</span>
        {mine.length === 0 ? <p className="hint">עוד אין תיקיות. שיחות נכנסות לבד רק מתיקייה משויכת, או אחרי שיוך השיחה עצמה.</p> : <div className="pick-list">{mine.map(({ f, p }) => (
          <div key={f} className="pick-row"><span><bdi>{f}</bdi>{projects.length > 1 && <span className="hint"> · <Parts text={projectLabel(p)} /></span>}</span><button className="btn count" disabled={busy} aria-label={`ביטול השיוך של ${f}`} onClick={() => unmap(f)}>ביטול השיוך</button></div>
        ))}</div>}
      </div>
      <div className="pick"><span className="pick-title">הצעות: תיקיות מהפעילות שעוד לא שויכו</span>
        {target}
        {unmapped.length > 8 && <input type="search" aria-label="חיפוש תיקייה" placeholder="חיפוש תיקייה" value={q} onChange={(e) => setQ(e.target.value)} />}
        {all.length === 0 ? <p className="hint">{unmapped.length ? "לא נמצאה התאמה" : "כל התיקיות מהפעילות כבר משויכות."}</p> : <div className="pick-list">{all.slice(0, 50).map(([f, c]) => (
          <div key={f} className="pick-row"><span><bdi>{f}</bdi> <span className="hint">{c.toLocaleString("en-US")} בקשות</span></span><button className="btn count" disabled={busy || to == null} aria-label={`שיוך ${f} לפרויקט`} title={to == null ? "קודם בוחרים לאיזה פרויקט" : "כל הפעילות מהתיקייה, גם מהעבר, תיכנס לפרויקט"} onClick={() => map(f)}>שיוך לפרויקט</button></div>
        ))}</div>}
        {all.length > 50 && <p className="hint">מוצגות 50 הראשונות. מצמצמים בחיפוש.</p>}
      </div>
    </div>
  );
}

const Cells = ({ r, cols }: { r: CostRow; cols: ProjectColumn[] }) => <>{cols.map((c) => <td key={c}><Words v={cellText(r, c)} /></td>)}</>;

function Part({ part, rows, cols }: { part: ProjectPart; rows: CostRow[]; cols: ProjectColumn[] }) {
  return (
    <section className="ps-part" aria-label={partHe[part]}>
      <h4>{partHe[part]}</h4>
      <div className="ps-scroll">
        <table>
          <thead><tr><th>{partHe[part].replace("לפי ", "")}</th>{cols.map((c) => <th key={c}>{columnHe[c]}</th>)}</tr></thead>
          <tbody>{rows.map((r) => <tr key={r.key}><td className="ps-name"><span className="conv-cell">{r.provider && <ProviderGlyph p={r.provider} size={16} />}<span dir="auto">{rowName(part, r)}</span></span></td><Cells r={r} cols={cols} /></tr>)}</tbody>
        </table>
      </div>
    </section>
  );
}

function ConversationPart({ rows, cols, busy, choose, to, target }: { rows: ConversationCost[]; cols: ProjectColumn[]; busy: boolean; choose: (ids: string[], on: boolean) => Promise<void>; to: number | null; target: ReactNode }) {
  const [page, setPage] = useState(0);
  const [q, setQ] = useState("");
  const [adding, setAdding] = useState(false);
  const n = q.trim().toLowerCase();
  const found = useMemo(() => (n ? rows.filter((r) => [rowName("conversation", r), r.account, toolLabel(r.tool)].some((x) => x?.toLowerCase().includes(n))) : rows), [rows, n]);
  const pages = Math.max(1, Math.ceil(found.length / PER_PAGE)), at = Math.min(page, pages - 1);
  const shown = found.slice(at * PER_PAGE, (at + 1) * PER_PAGE), real = shown.filter((r) => r.key);
  const allIn = real.length > 0 && real.every((r) => r.choice !== "removed");
  return (
    <section className="ps-part" aria-label={partHe.conversation}>
      <div className="ps-bar">
        <h4>{partHe.conversation}</h4>
        <span className="hint">הסימון קובע מה נכלל בסיכום. שינוי ביד נשמר לפרויקט.</span>
        {rows.length > 8 && <input type="search" aria-label="חיפוש ברשימת השיחות" placeholder="חיפוש ברשימה" value={q} onChange={(e) => { setQ(e.target.value); setPage(0); }} />}
        <button className="btn end" aria-expanded={adding} onClick={() => setAdding(!adding)}><Search size={14} aria-hidden /> הוספת שיחה אחרת</button>
      </div>
      {adding && <AddConversation inList={rows} busy={busy} add={(id) => choose([id], true)} to={to} target={target} />}
      {rows.length === 0 ? <p className="hint">אין שיחות בסיכום.</p> : found.length === 0 ? <p className="hint">לא נמצאה התאמה.</p> : (
        <div className="ps-scroll">
          <table>
            <thead><tr>
              <th className="ps-tick"><input type="checkbox" aria-label="כל השיחות בעמוד בתוך הסיכום" checked={allIn} disabled={!real.length} onChange={(e) => void choose(real.filter((r) => (r.choice === "removed") === e.target.checked).map((r) => r.key), e.target.checked)} /></th>
              <th>שיחה</th>{cols.map((c) => <th key={c}>{columnHe[c]}</th>)}
            </tr></thead>
            <tbody>{shown.map((r) => {
              const name = rowName("conversation", r);
              return (
                <tr key={r.key} className={r.choice === "removed" ? "removed" : undefined}>
                  <td className="ps-tick">{r.key && <input type="checkbox" aria-label={`בתוך הסיכום: ${name}`} checked={r.choice !== "removed"} onChange={(e) => void choose([r.key], e.target.checked)} />}</td>
                  <td className="ps-name"><span className="conv-cell">{r.provider && <ProviderGlyph p={r.provider} size={16} />}<span>
                    <strong dir="auto">{name}</strong>
                    <span className="hint">{[toolLabel(r.tool) ?? "כלי לא ידוע", r.sum.requests ? (accountOf(r) === UNKNOWN ? "חשבון לא ידוע" : accountOf(r)) : null, r.last_day ? r.last_day.split("-").reverse().join(".") : "אין שימוש בתקופה"].filter(Boolean).map((x, i) => <span key={i}>{i > 0 && " · "}<bdi>{x}</bdi></span>)}</span>
                  </span>{r.choice !== "auto" && <span className={`badge nodot ${r.choice === "added" ? "" : "warn"}`} style={{ flex: "none" }}>{choiceHe[r.choice]}</span>}</span></td>
                  <Cells r={r} cols={cols} />
                </tr>
              );
            })}</tbody>
          </table>
        </div>
      )}
      <Pager page={at} pages={pages} label={`עמוד ${at + 1} מתוך ${pages}`} onPage={setPage} />
    </section>
  );
}

/** A conversation of another folder, or of none: found by name and added by hand. */
function AddConversation({ inList, busy, add, to, target }: { inList: ConversationCost[]; busy: boolean; add: (id: string) => Promise<void>; to: number | null; target: ReactNode }) {
  const [q, setQ] = useState("");
  const [res, setRes] = useState<{ q: string; items: Conversation[]; total: number } | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const text = q.trim();
  useEffect(() => {
    if (!text) return;
    let live = true;
    const t = window.setTimeout(() => biz.conversations({ q: text, limit: 10 }).then((r) => { if (live) { setRes({ q: text, ...r }); setErr(null); } }).catch((e) => { if (live) setErr(clean(e)); }), 250);
    return () => { live = false; window.clearTimeout(t); };
  }, [text]);
  const hit = text && res?.q === text ? res : null;
  return (
    <div className="ps-box">
      {target}
      <label className="row" style={{ gap: 8, flexWrap: "wrap" }}>חיפוש בכל השיחות <input type="search" autoFocus placeholder="שם, חשבון או תיקייה" value={q} onChange={(e) => setQ(e.target.value)} style={{ flex: 1, minWidth: 160 }} /></label>
      {err && <div className="err" role="alert">{err}</div>}
      {hit && (hit.items.length === 0 ? <p className="hint" role="status">לא נמצאו שיחות</p> : <div className="pick-list">{hit.items.map((c) => {
        const there = inList.some((r) => r.key === c.id && r.choice !== "removed"), where = c.project_name ?? c.folder_project_name ?? c.folder;
        return (
          <div key={c.id} className="pick-row">{c.provider && <ProviderGlyph p={c.provider} size={16} />}
            <span><bdi>{c.title}</bdi> <span className="hint">{[where, c.account_label, stamp(c.updated_at)].filter(Boolean).map((x, i) => <span key={i}>{i > 0 && " · "}<bdi>{x}</bdi></span>)}</span></span>
            {there ? <span className="hint count">כבר בסיכום</span> : <button className="btn count" disabled={busy || (to == null && !inList.some((r) => r.key === c.id))} title={to == null ? "קודם בוחרים לאיזה פרויקט" : undefined} aria-label={`הוספה לסיכום: ${c.title}`} onClick={() => void add(c.id)}>הוספה</button>}
          </div>
        );
      })}</div>)}
      {hit && hit.total > hit.items.length && <p className="hint">{`מוצגות ${hit.items.length} מתוך ${hit.total.toLocaleString("en-US")}. מצמצמים את החיפוש.`}</p>}
    </div>
  );
}
