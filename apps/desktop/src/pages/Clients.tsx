// Clients → projects → work items, time and hour bank, per-project daily timeline and client reports.
// Every screen fits the window: lists are paged, long text opens in a dialog.
import { Calculator, FileDown, FolderOpen, Pause, Play, Square } from "lucide-react";
import { useCallback, useEffect, useMemo, useRef, useState } from "react";
import {
  approvedText, biz, daysAgo, decisionHe, hm, kindHe, notCovered, statusHe, todayLocal, undecidedOf,
  type Balance, type BizOverview, type BizProject, type HoursCheck, type ReportRequest, type ReportRow, type TimeEntry, type WorkRow,
} from "../bizApi";
import { Card, Empty, More, Pager, SubTabs, usePaged, useDialog } from "../components/common";
import { stamp } from "../format";
import { ConversationTimers } from "../components/ConversationTimers";
import { BankNotice } from "../components/BankNotice";
import { ProjectSummary } from "../components/ProjectSummary";
import { checkHours, HoursDialog, HoursNote, type HoursQuestion } from "../components/ReportHours";

type Tab = "clients" | "items" | "time" | "timeline" | "reports";
const tabs: [Tab, string][] = [["clients", "לקוחות ופרויקטים"], ["items", "משימות"], ["time", "שעות ובנק שעות"], ["timeline", "ציר זמן יומי"], ["reports", "דוחות ללקוח"]];
const statuses = Object.keys(statusHe);
const err = (e: unknown) => "שגיאה: " + String(e).replace(/^Error:\s*/, "");

export function Clients() {
  const [tab, setTab] = useState<Tab>("clients");
  const [ov, setOv] = useState<BizOverview | null>(null);
  const [clientId, setClientId] = useState<number | null>(null);
  const [projectId, setProjectId] = useState<number | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const load = useCallback(() => { biz.overview().then(setOv).catch((e) => setMsg(err(e))); }, []);
  useEffect(() => { load(); }, [load]);
  const projects = useMemo(() => (ov?.projects ?? []).filter((p) => clientId == null || p.client_id === clientId), [ov, clientId]);
  useEffect(() => { if (projectId != null && !projects.some((p) => p.id === projectId)) setProjectId(null); }, [projects, projectId]);
  const say = (m: string) => { setMsg(m); load(); };
  const project = ov?.projects.find((p) => p.id === projectId) ?? null;

  return (
    <div className="page">
      <div className="page-head">
        <h2>לקוחות ופרויקטים</h2>
        <SubTabs label="לקוחות" tabs={tabs} value={tab} onChange={(t) => { setTab(t); setMsg(null); }} />
      </div>
      <div className="card mini-form">
        <select aria-label="לקוח" value={clientId ?? ""} onChange={(e) => setClientId(e.target.value ? Number(e.target.value) : null)}>
          <option value="">כל הלקוחות</option>
          {ov?.clients.map((c) => <option key={c.id} value={c.id}>{c.name}{c.kind === "internal" ? " (פנימי)" : ""}</option>)}
        </select>
        <select aria-label="פרויקט" value={projectId ?? ""} onChange={(e) => setProjectId(e.target.value ? Number(e.target.value) : null)}>
          <option value="">{tab === "items" || tab === "time" ? "כל הפרויקטים" : "בחר פרויקט"}</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.client_name} · {p.name}</option>)}
        </select>
        {project && ov?.progress[project.id] && <span className="hint" style={{ margin: 0 }}>התקדמות: {ov.progress[project.id].percent ?? "לא ידוע"}{ov.progress[project.id].percent ? "%" : ""} · {ov.progress[project.id].completed}/{ov.progress[project.id].items} הושלמו</span>}
      </div>
      {msg && <div className="banner demo" role="status">{msg}</div>}
      {tab === "clients" && ov && <ClientsTab ov={ov} say={say} pick={(c, p) => { setClientId(c); setProjectId(p); }} />}
      {tab === "items" && ov && <ItemsTab ov={ov} clientId={clientId} projectId={projectId} say={say} />}
      {tab === "time" && ov && <TimeTab ov={ov} clientId={clientId} projectId={projectId} say={say} />}
      {tab === "timeline" && (project ? <TimelineTab project={project} say={say} /> : <Card><Empty>בחר פרויקט כדי לראות את ציר הזמן היומי שלו.</Empty></Card>)}
      {tab === "reports" && ov && <ReportsTab ov={ov} clientId={clientId} projectId={projectId} say={say} openTime={() => setTab("time")} />}
    </div>
  );
}

// ------------------------------------------------------------------ clients and projects
function ClientsTab({ ov, say, pick }: { ov: BizOverview; say: (m: string) => void; pick: (c: number, p: number | null) => void }) {
  const [c, setC] = useState({ name: "", kind: "client", contact: "" });
  const [p, setP] = useState({ client: "", name: "", kind: "retainer" });
  const [map, setMap] = useState<Record<string, string>>({});
  const [summary, setSummary] = useState<number | null>(null);
  const rows = ov.clients;
  const paged = usePaged(rows, 64, 0);
  const folders = usePaged(ov.unmapped_folders, 44, 0);
  const act = async (f: () => Promise<unknown>, ok: string) => { try { await f(); say(ok); } catch (e) { say(err(e)); } };
  return (
    <>
      {summary != null && <ProjectSummary projects={[summary]} onClose={() => { setSummary(null); say(""); }} />}
      <div className="split">
        <Card title="לקוח חדש">
          <div className="mini-form">
            <input aria-label="שם לקוח" placeholder="שם הלקוח" value={c.name} onChange={(e) => setC({ ...c, name: e.target.value })} />
            <select aria-label="סוג" value={c.kind} onChange={(e) => setC({ ...c, kind: e.target.value })}><option value="client">לקוח</option><option value="internal">פנימי (העסק שלי)</option></select>
            <input aria-label="איש קשר" placeholder="איש קשר (רשות)" value={c.contact} onChange={(e) => setC({ ...c, contact: e.target.value })} />
            <button className="btn primary" disabled={!c.name.trim()} onClick={() => act(async () => { await biz.addClient(c.name.trim(), c.kind, c.contact.trim()); setC({ name: "", kind: "client", contact: "" }); }, "הלקוח נוסף")}>הוסף</button>
          </div>
        </Card>
        <Card title="פרויקט חדש">
          <div className="mini-form">
            <select aria-label="לקוח לפרויקט" value={p.client} onChange={(e) => setP({ ...p, client: e.target.value })}>
              <option value="">בחר לקוח…</option>
              {ov.clients.map((x) => <option key={x.id} value={x.id}>{x.name}</option>)}
            </select>
            <input aria-label="שם פרויקט" placeholder="שם הפרויקט" value={p.name} onChange={(e) => setP({ ...p, name: e.target.value })} />
            <select aria-label="סוג פרויקט" value={p.kind} onChange={(e) => setP({ ...p, kind: e.target.value })}><option value="retainer">שעות חודשיות / בנק</option><option value="adhoc">פרויקט חד־פעמי</option><option value="internal">פנימי</option></select>
            <button className="btn primary" disabled={!p.client || !p.name.trim()} onClick={() => act(async () => { await biz.addProject(Number(p.client), p.name.trim(), p.kind); setP({ ...p, name: "" }); }, "הפרויקט נוסף")}>הוסף</button>
          </div>
        </Card>
      </div>
      <div className="split wide-left grow">
        <Card className="fit-card" title={`לקוחות (${rows.length})`}>
          <div className="fit" ref={paged.ref}>
            {rows.length === 0 && <Empty>אין עדיין לקוחות. הוסף לקוח, ואז פרויקט, משימות ושעות.</Empty>}
            {paged.slice.map((cl) => {
              const ps = ov.projects.filter((x) => x.client_id === cl.id);
              const cs = ov.contracts.filter((x) => x.client_id === cl.id && !x.archived);
              return (
                <div key={cl.id} className="sub-card" style={{ marginBottom: 6 }}>
                  <div className="row space"><span className="label">{cl.name}{cl.kind === "internal" ? " · פנימי" : ""}</span>
                    <span className="hint" style={{ margin: 0 }}>{cs.map((k) => { const b = ov.balances[k.id]; return b ? `${k.name}: יתרה ${hm(b.balance_minutes)}` : k.name; }).join(" · ") || "אין בנק שעות"}</span></div>
                  <div className="row" style={{ gap: 6, flexWrap: "wrap" }}>
                    {ps.length === 0 ? <span className="hint" style={{ margin: 0 }}>אין פרויקטים</span> : ps.map((x) => (
                      <span key={x.id} className="sum-chip"><button className="btn" style={{ padding: "2px 10px" }} onClick={() => pick(cl.id, x.id)}>{x.name} · {ov.progress[x.id]?.percent ?? "—"}{ov.progress[x.id]?.percent ? "%" : ""}</button>
                        <button className="btn icon-only" aria-label={`סיכום פרויקט: ${x.name}`} title="סיכום פרויקט: כמה עלתה עבודת ה־AI" onClick={() => setSummary(x.id)}><Calculator size={14} aria-hidden /></button></span>
                    ))}
                    {cs.map((k) => <BankNotice key={k.id} client={cl} bank={k} balance={ov.balances[k.id]} />)}
                  </div>
                </div>
              );
            })}
          </div>
          <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
        </Card>
        <Card className="fit-card" title="תיקיות שלא שויכו לפרויקט" extra={<More iconOnly title="שיוך תיקייה לפרויקט"><p>פעילות של Claude Code, Codex ו־Gemini CLI מגיעה עם שם התיקייה שבה עבדו. שיוך תיקייה לפרויקט מחבר אליו את כל הפעילות שלה, כולל העבר. תיקייה אחת שייכת לפרויקט אחד בלבד.</p></More>}>
          <div className="fit" ref={folders.ref}>
            {ov.unmapped_folders.length === 0 && <Empty>כל התיקיות שנצפו משויכות.</Empty>}
            {folders.slice.map(([f, n]) => (
              <div key={f} className="mini-form" style={{ height: 40, flexWrap: "nowrap" }}>
                <span style={{ flex: "1 1 140px", minWidth: 100, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title={f}><bdi>{f}</bdi> <span className="hint">({n})</span></span>
                <select aria-label={`פרויקט לתיקייה ${f}`} value={map[f] ?? ""} onChange={(e) => setMap({ ...map, [f]: e.target.value })}>
                  <option value="">פרויקט…</option>
                  {ov.projects.map((x) => <option key={x.id} value={x.id}>{x.client_name} · {x.name}</option>)}
                </select>
                <button className="btn" disabled={!map[f]} onClick={() => act(() => biz.mapProject(Number(map[f]), "folder", f), "התיקייה שויכה")}>שייך</button>
              </div>
            ))}
          </div>
          <Pager page={folders.page} pages={folders.pages} label={`עמוד ${folders.page + 1} מתוך ${folders.pages}`} onPage={folders.setPage} />
        </Card>
      </div>
    </>
  );
}

// ------------------------------------------------------------------ work items
function ItemsTab({ ov, clientId, projectId, say }: { ov: BizOverview; clientId: number | null; projectId: number | null; say: (m: string) => void }) {
  const [rows, setRows] = useState<WorkRow[]>([]);
  const [sel, setSel] = useState<number | null>(null);
  const [n, setN] = useState({ title: "", kind: "development", due: "", hours: "" });
  const load = useCallback(() => { biz.workItems(projectId, clientId).then(setRows).catch((e) => say(err(e))); }, [projectId, clientId]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { load(); }, [load]);
  const paged = usePaged(rows, 38, 34);
  const current = rows.find((r) => r.item.id === sel) ?? null;
  const act = async (f: () => Promise<unknown>, ok: string) => { try { await f(); say(ok); load(); } catch (e) { say(err(e)); } };
  const projName = (id: number) => ov.projects.find((p) => p.id === id)?.name ?? "";
  return (
    <>
      <Card title="משימה חדשה">
        <div className="mini-form">
          <input aria-label="כותרת משימה" placeholder={projectId ? "כותרת המשימה" : "בחר קודם פרויקט למעלה"} disabled={!projectId} value={n.title} onChange={(e) => setN({ ...n, title: e.target.value })} style={{ flex: 1, minWidth: 200 }} />
          <select aria-label="סוג עבודה" value={n.kind} onChange={(e) => setN({ ...n, kind: e.target.value })}>{Object.entries(kindHe).map(([k, v]) => <option key={k} value={k}>{v}</option>)}</select>
          <label className="row" style={{ gap: 4 }}>יעד<input type="date" aria-label="תאריך יעד" value={n.due} onChange={(e) => setN({ ...n, due: e.target.value })} /></label>
          <input aria-label="שעות מתוכננות" className="ltr" placeholder="שעות מתוכננות" style={{ width: 120 }} value={n.hours} onChange={(e) => setN({ ...n, hours: e.target.value })} />
          <button className="btn primary" disabled={!projectId || !n.title.trim()} onClick={() => act(async () => {
            await biz.addWorkItem({ project_id: projectId!, kind: n.kind, title: n.title.trim(), due_date: n.due || null, planned_hours: n.hours.trim() || null, received_at: todayLocal() });
            setN({ ...n, title: "", hours: "" });
          }, "המשימה נוספה")}>הוסף</button>
        </div>
      </Card>
      <div className={`grow ${current ? "split wide-left" : ""}`} style={{ display: current ? undefined : "flex" }}>
        <Card className="fit-card">
          <div className="fit" ref={paged.ref}>
            {rows.length === 0 ? <Empty>אין משימות. בחר פרויקט והוסף משימה.</Empty> : (
              <table>
                <thead><tr><th style={{ width: 70 }}>קוד</th><th style={{ width: "34%" }}>משימה</th><th>פרויקט</th><th>מצב</th><th style={{ width: 70 }}>שעות</th><th>חיוב</th><th style={{ width: 108 }}>יעד</th></tr></thead>
                <tbody>
                  {paged.slice.map((r) => (
                    <tr key={r.item.id} onClick={() => setSel(r.item.id)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && setSel(r.item.id)}>
                      <td className="ltr">{r.item.code}</td>
                      <td title={r.item.title}>{r.item.title}</td>
                      <td>{projName(r.item.project_id)}</td>
                      <td><span className={`badge ${r.item.status === "blocked" ? "bad" : r.item.status === "client_approved" || r.item.status === "closed" ? "ok" : "muted"}`}>{statusHe[r.item.status] ?? r.item.status}</span></td>
                      <td className="ltr">{hm(r.minutes.worked)}</td>
                      <td>{r.decision ? undecidedOf(r) > 0 && r.decision.decision !== "pending" ? <span className="badge warn" title={`החלטה קיימת: ${decisionHe[r.decision.decision]}`}>ממתין להחלטה {hm(undecidedOf(r))}</span> : decisionHe[r.decision.decision] : r.minutes.overage > 0 ? <span className="badge warn">חריגה {hm(r.minutes.overage)}</span> : <span className="muted">—</span>}</td>
                      <td className="ltr">{r.item.due_date ?? "—"}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
        </Card>
        {current && <ItemPanel row={current} close={() => setSel(null)} act={act} />}
      </div>
    </>
  );
}

function ItemPanel({ row, close, act }: { row: WorkRow; close: () => void; act: (f: () => Promise<unknown>, ok: string) => void }) {
  const w = row.item;
  const [to, setTo] = useState("");
  const [note, setNote] = useState("");
  const [evidence, setEvidence] = useState("");
  const [bill, setBill] = useState({ decision: "overage_billed", billed: "", waived: "", reason: "" });
  const [hist, setHist] = useState<Awaited<ReturnType<typeof biz.history>> | null>(null);
  useEffect(() => { setTo(""); setNote(""); setEvidence(""); setHist(null); }, [w.id]);
  const need = to === "blocked" ? "סיבה לחסימה (חובה)" : to === "client_approved" ? "מי אישר ואיך (חובה)" : "הערה (רשות)";
  const toMin = (s: string) => { const m = /^(\d+)(?::(\d{1,2}))?$/.exec(s.trim()); return m ? Number(m[1]) * 60 + Number(m[2] ?? 0) : NaN; };
  return (
    <Card className="fit-card" title={<span className="ltr">{w.code}</span>} extra={<button className="btn" onClick={close}>סגירה</button>}>
      <div style={{ display: "flex", flexDirection: "column", gap: 6, minHeight: 0 }}>
        <strong>{w.title}</strong>
        <div className="hint" style={{ margin: 0 }}>{kindHe[w.kind] ?? w.kind} · {statusHe[w.status]} · עבודה {hm(row.minutes.worked)} · מהבנק {hm(row.minutes.deducted)} · חריגה {hm(row.minutes.overage)} · ממתין לאישור {hm(row.minutes.pending)}</div>
        <div className="hint" style={{ margin: 0 }}>הושלם: {w.completed_at?.slice(0, 10) ?? "—"} · אושר על ידי בעל העסק: {w.owner_approved_at?.slice(0, 10) ?? "—"} · נמסר: {w.delivered_at?.slice(0, 10) ?? "—"} · אושר על ידי הלקוח: {w.client_approved_at?.slice(0, 10) ?? "—"}</div>
        <div className="mini-form">
          <select aria-label="מצב חדש" value={to} onChange={(e) => setTo(e.target.value)}>
            <option value="">שנה מצב…</option>
            {statuses.filter((s) => s !== w.status).map((s) => <option key={s} value={s}>{statusHe[s]}</option>)}
          </select>
          <input aria-label="הערה למעבר" placeholder={need} value={note} onChange={(e) => setNote(e.target.value)} style={{ flex: 1, minWidth: 120 }} />
          {to === "client_approved" && <input aria-label="ראיה לאישור" placeholder="ראיה: מייל, הודעה, מסמך" value={evidence} onChange={(e) => setEvidence(e.target.value)} />}
          <button className="btn primary" disabled={!to} onClick={() => act(() => biz.transition(w.id, to, note, evidence), `המצב עודכן ל"${statusHe[to]}"`)}>עדכן</button>
        </div>
        <div className="mini-form">
          <button className="btn" disabled={!w.completed_at || !!w.owner_approved_at} onClick={() => act(() => biz.ownerApprove(w.id), "אושר על ידי בעל העסק")}>אישור בעל העסק</button>
          <button className="btn" onClick={() => biz.history(w.id).then(setHist).catch(() => {})}>היסטוריה</button>
        </div>
        {row.minutes.overage > 0 && (
          <div className="sub-card">
            <strong>החלטת חיוב על חריגה של {hm(row.minutes.overage)}</strong>
            <div className="hint" style={{ margin: 0 }}>
              {row.decision && <>ההחלטה הקיימת: לחיוב {hm(row.decision.billed_minutes)}, ויתור {hm(row.decision.waived_minutes)}. </>}עדיין ממתין להחלטה: {hm(undecidedOf(row))}. החלטה חדשה היא על כל החריגה של המשימה, מכל החודשים, והיא מחליפה את הקודמת. בדוחות השעות מתחלקות לפי תאריך העבודה, מהישנה לחדשה.
            </div>
            <div className="mini-form">
              <select aria-label="החלטה" value={bill.decision} onChange={(e) => setBill({ ...bill, decision: e.target.value })}>
                {["overage_billed", "overage_waived", "partial", "pending", "not_billable"].map((d) => <option key={d} value={d}>{decisionHe[d]}</option>)}
              </select>
              <input aria-label="שעות לחיוב" className="ltr" placeholder="לחיוב ש:דד" style={{ width: 96 }} value={bill.billed} onChange={(e) => setBill({ ...bill, billed: e.target.value })} />
              <input aria-label="שעות ללא חיוב" className="ltr" placeholder="ויתור ש:דד" style={{ width: 96 }} value={bill.waived} onChange={(e) => setBill({ ...bill, waived: e.target.value })} />
              <input aria-label="סיבה" placeholder="סיבה (חובה בוויתור)" value={bill.reason} onChange={(e) => setBill({ ...bill, reason: e.target.value })} />
              <button className="btn" onClick={() => {
                const b = bill.billed ? toMin(bill.billed) : bill.decision === "overage_billed" ? row.minutes.overage : 0;
                const wv = bill.waived ? toMin(bill.waived) : bill.decision === "overage_waived" ? row.minutes.overage : 0;
                act(() => biz.decideBilling(w.id, bill.decision, b, wv, "none", bill.reason), "ההחלטה נשמרה");
              }}>שמור החלטה</button>
            </div>
          </div>
        )}
        {hist && (
          <div className="fit" style={{ fontSize: 12.5 }}>
            {hist.events.slice(-8).map((e, i) => <div key={i}><span className="ltr muted">{stamp(e.at)}</span> {e.actor}: {e.from_status ? `${statusHe[e.from_status] ?? e.from_status} ← ` : ""}{e.to_status ? statusHe[e.to_status] ?? e.to_status : e.event}{e.note ? ` (${e.note})` : ""}</div>)}
          </div>
        )}
      </div>
    </Card>
  );
}

// ------------------------------------------------------------------ time and hour bank
function TimeTab({ ov, clientId, projectId, say }: { ov: BizOverview; clientId: number | null; projectId: number | null; say: (m: string) => void }) {
  const [entries, setEntries] = useState<TimeEntry[]>([]);
  const [items, setItems] = useState<WorkRow[]>([]);
  const [f, setF] = useState({ item: "", date: todayLocal(), minutes: "", desc: "" });
  const [fix, setFix] = useState<{ id: number; minutes: string; reason: string } | null>(null);
  const [link, setLink] = useState<{ entry: TimeEntry; items: WorkRow[]; item: string } | null>(null);
  const fixBox = useDialog(() => setFix(null));
  const linkBox = useDialog(() => setLink(null));
  const [k, setK] = useState({ name: "", hours: "", start: todayLocal(), rate: "" });
  const [ledgerFor, setLedgerFor] = useState<number | null>(null);
  const load = useCallback(() => {
    biz.timeEntries(projectId, clientId, daysAgo(62), todayLocal()).then(setEntries).catch((e) => say(err(e)));
    if (projectId) biz.workItems(projectId, null).then(setItems).catch(() => setItems([])); else setItems([]);
  }, [projectId, clientId]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { load(); const iv = window.setInterval(load, 15000); return () => window.clearInterval(iv); }, [load]);
  const act = async (fn: () => Promise<unknown>, ok: string) => { try { await fn(); say(ok); load(); } catch (e) { say(err(e)); } };
  const approve = async (e: TimeEntry) => { try { say(approvedText(await biz.approveTime(e.id))); load(); } catch (x) { say(err(x)); } };
  // a task that already has a billing decision cannot take approved time (the backend refuses too)
  const openLink = (e: TimeEntry) => biz.workItems(e.project_id, null).then((ws) => setLink({ entry: e, items: ws.filter((w) => !w.decision), item: "" })).catch((x) => say(err(x)));
  const running = entries.find((e) => e.state === "running" || e.state === "paused");
  const visible = entries.filter((e) => e.state !== "superseded" && e.state !== "void");
  const paged = usePaged(visible, 38, 34);
  const client = clientId ?? ov.projects.find((p) => p.id === projectId)?.client_id ?? null;
  const contracts = ov.contracts.filter((c) => !c.archived && (client == null || c.client_id === client));
  const toMin = (s: string) => { const m = /^(\d+)(?::(\d{1,2}))?$/.exec(s.trim()); return m ? Number(m[1]) * (m[2] != null ? 60 : 1) + Number(m[2] ?? 0) : NaN; };
  return (
    <>
      <Card title="טיימרים לשיחות AI" extra={<More iconOnly title="איך זה עובד"><p>כל שיחה חדשה עם AI (Claude Code, Codex, Grok ועוד) מקבלת טיימר משלה ברגע שהאפליקציה רואה אותה, וקופץ חלון קטן. כמה שיחות במקביל נמדדות כל אחת בנפרד.</p><p>אפשר לשייך לקוח ופרויקט מיד או אחרי שהשיחה הסתיימה. שיחה מסתיימת לבד אחרי זמן בלי פעילות (ברירת מחדל 15 דקות), והזמן הנמדד הוא מההתחלה עד הפעילות האחרונה. אחרי סיום ושיוך נוצרת רשומת זמן כטיוטה שממתינה לאישור, ורק אחרי אישור היא יורדת מהבנק.</p><p>לכל שיחה בוחרים ערוץ: עם חיוב, או בלי חיוב. בשניהם הזמן נמדד ונרשם בפרויקט, אבל זמן בלי חיוב לא יורד מבנק השעות גם אחרי אישור.</p></More>}>
        <ConversationTimers />
      </Card>
      <div className="split">
        <Card title="דיווח שעות" extra={<More iconOnly title="איך שעות יורדות מהבנק"><p>שעה יורדת מבנק השעות רק כשרשומת הזמן מאושרת, ופעם אחת בלבד. אם אין מספיק יתרה, היתרה יורדת והשאר נרשם כחריגה. חריגה לא מחויבת ולא נמחלת אוטומטית: מחליטים עליה במשימה. לחריגה בלי משימה לוחצים "שייך למשימה", ואז מחליטים עליה שם.</p><p>אם אין בנק שמכסה את תאריך העבודה, השעות מאושרות אבל לא יורדות משום בנק. אם נוסף אחר כך בנק לתאריך הזה: לחץ "תקן" על הרשומה ואשר אותה שוב.</p><p>תיקון של רשומה מאושרת לא מוחק אותה: נוצרת רשומה חדשה ותנועת התאמה בבנק, עם סיבה ושם המאשר.</p><p>זמן AI (זמן הריצה של סוכנים) מוצג בנפרד ואינו נחשב שעות עבודה ואינו יורד מהבנק.</p></More>}>
          <div className="mini-form">
            {running ? (
              <>
                <span className="badge warn">{running.state === "running" ? "טיימר רץ" : "טיימר מושהה"} · {ov.projects.find((p) => p.id === running.project_id)?.name}</span>
                {running.state === "running"
                  ? <button className="btn" onClick={() => act(() => biz.timer("pause", { id: running.id }), "הושהה")}><Pause size={14} /> השהה</button>
                  : <button className="btn" onClick={() => act(() => biz.timer("resume", { id: running.id }), "ממשיך")}><Play size={14} /> המשך</button>}
                <button className="btn primary" onClick={() => act(() => biz.timer("stop", { id: running.id }), "נעצר. הרשומה ממתינה לאישור.")}><Square size={14} /> עצור</button>
              </>
            ) : (
              <>
                <select aria-label="משימה לטיימר" value={f.item} onChange={(e) => setF({ ...f, item: e.target.value })} disabled={!projectId}>
                  <option value="">{projectId ? "ללא משימה" : "בחר פרויקט למעלה"}</option>
                  {items.map((w) => <option key={w.item.id} value={w.item.id}>{w.item.code} {w.item.title}</option>)}
                </select>
                <button className="btn primary" disabled={!projectId} onClick={() => act(() => biz.timer("start", { projectId: projectId!, workItemId: f.item ? Number(f.item) : null, description: f.desc }), "הטיימר התחיל")}><Play size={14} /> התחל טיימר</button>
              </>
            )}
          </div>
          <div className="mini-form" style={{ marginTop: 6 }}>
            <input type="date" aria-label="תאריך עבודה" value={f.date} max={todayLocal()} onChange={(e) => setF({ ...f, date: e.target.value })} />
            <input aria-label="משך" className="ltr" placeholder="ש:דד או דקות" style={{ width: 110 }} value={f.minutes} onChange={(e) => setF({ ...f, minutes: e.target.value })} />
            <input aria-label="תיאור" placeholder="מה נעשה" value={f.desc} onChange={(e) => setF({ ...f, desc: e.target.value })} style={{ flex: 1, minWidth: 100 }} />
            <button className="btn" disabled={!projectId || !(toMin(f.minutes) > 0)} onClick={() => act(async () => { await biz.addManualTime(projectId!, f.item ? Number(f.item) : null, f.date, toMin(f.minutes), f.desc); setF({ ...f, minutes: "", desc: "" }); }, "נרשם. ממתין לאישור.")}>הוסף ידנית</button>
          </div>
        </Card>
        <Card title="בנקי שעות" extra={<More iconOnly title="בנק שעות חדש"><p>בנק שעות שייך ללקוח (ואפשר גם לפרויקט מסוים). התחלה עם כמות שעות שנרכשה; אפשר להוסיף שעות, לבצע התאמה עם הערה, ולקבוע תעריף שעתי לחישוב חריגות בדוח.</p></More>}>
          <div className="mini-form">
            <input aria-label="שם הבנק" placeholder="שם (למשל: ריטיינר דצמבר)" value={k.name} onChange={(e) => setK({ ...k, name: e.target.value })} />
            <input aria-label="שעות שנרכשו" className="ltr" placeholder="שעות" style={{ width: 70 }} value={k.hours} onChange={(e) => setK({ ...k, hours: e.target.value })} />
            <input type="date" aria-label="תחילת תקופה" value={k.start} onChange={(e) => setK({ ...k, start: e.target.value })} />
            <input aria-label="תעריף לשעה" className="ltr" placeholder="₪ לשעה" style={{ width: 80 }} value={k.rate} onChange={(e) => setK({ ...k, rate: e.target.value })} />
            <button className="btn primary" disabled={client == null || !k.name.trim() || !(Number(k.hours) > 0)} onClick={() => act(async () => {
              await biz.addContract({ client_id: client!, project_id: projectId, name: k.name.trim(), period_start: k.start, hourly_rate: k.rate.trim() || null, rate_currency: k.rate.trim() ? "ILS" : null }, Math.round(Number(k.hours) * 60));
              setK({ ...k, name: "", hours: "" });
            }, "בנק השעות נוצר")}>צור</button>
          </div>
          <div className="row" style={{ gap: 6, marginTop: 6 }}>
            {contracts.length === 0 ? <span className="hint" style={{ margin: 0 }}>{client == null ? "בחר לקוח או פרויקט למעלה" : "אין בנק שעות ללקוח הזה"}</span> : contracts.map((c) => {
              const b: Balance | undefined = ov.balances[c.id];
              return <span key={c.id} className="bank-notice"><button className={`btn ${b?.alert ? "danger" : ""}`} onClick={() => setLedgerFor(c.id)}>{c.name}: {b ? `${hm(b.balance_minutes)} נותרו` : "—"}{b?.overage_minutes ? ` · חריגה ${hm(b.overage_minutes)}` : ""}</button><BankNotice client={ov.clients.find((x) => x.id === c.client_id)} bank={c} balance={b} /></span>;
            })}
          </div>
        </Card>
      </div>
      <Card className="fit-card grow time-entries" title={`רשומות זמן (${visible.length}, 62 ימים)`}>
        <div className="fit" ref={paged.ref}>
          {visible.length === 0 ? <Empty>אין רשומות זמן בתקופה.</Empty> : (
            <table>
              <thead><tr><th style={{ width: 108 }}>תאריך</th><th>פרויקט</th><th>תיאור</th><th style={{ width: 70 }}>משך</th><th>מצב</th><th style={{ width: 230 }}>פעולה</th></tr></thead>
              <tbody>
                {paged.slice.map((e) => (
                  <tr key={e.id}>
                    <td className="ltr">{e.work_date}</td>
                    <td>{ov.projects.find((p) => p.id === e.project_id)?.name}</td>
                    <td title={e.description ?? ""}>{e.description ?? <span className="muted">—</span>}</td>
                    <td className="ltr">{hm(e.minutes)}</td>
                    <td>{e.state === "approved" ? (notCovered(e) ? <span className="badge warn" title="אין בנק שעות שמכסה את תאריך העבודה, ולכן לא ירדו שעות">אושר · לא ירד מהבנק</span>
                      : e.overage_minutes > 0 && e.work_item_id == null ? <span className="badge warn" title="חריגה בלי משימה ממתינה להחלטה. שייך למשימה כדי להחליט אם לחייב.">חריגה {hm(e.overage_minutes)} · להחלטה</span>
                      : <span className="badge ok">אושר{e.overage_minutes ? ` · חריגה ${hm(e.overage_minutes)}` : ""}</span>) : e.state === "draft" ? <span className="badge warn">ממתין לאישור</span> : <span className="badge muted">{e.state === "running" ? "רץ" : e.state === "paused" ? "מושהה" : e.state}</span>}{e.billable === false && <> <span className="badge muted" title="נמדד ונרשם, לא יורד מבנק השעות">בלי חיוב</span></>}</td>
                    <td onClick={(x) => x.stopPropagation()}>
                      {e.state === "draft" && <><button className="btn" onClick={() => approve(e)}>אשר</button> <button className="btn" title="העבר בין מדידה עם חיוב למדידה בלי חיוב" onClick={() => act(() => biz.setTimeBillable(e.id, e.billable === false), e.billable === false ? "הרשומה לחיוב" : "הרשומה בלי חיוב")}>{e.billable === false ? "לחיוב" : "בלי חיוב"}</button> <button className="btn" onClick={() => act(() => biz.timer("void", { id: e.id }), "בוטל")}>בטל</button></>}
                      {e.state === "approved" && <button className="btn" onClick={() => setFix({ id: e.id, minutes: hm(e.minutes), reason: "" })}>תקן</button>}
                      {e.state === "approved" && e.work_item_id == null && <> <button className="btn" onClick={() => openLink(e)}>שייך למשימה</button></>}
                    </td>
                  </tr>
                ))}
              </tbody>
            </table>
          )}
        </div>
        <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
      </Card>
      {fix && (
        <div className="drawer-bg" onClick={() => setFix(null)}>
          <div ref={fixBox} className="card drawer" role="dialog" aria-modal="true" aria-label="תיקון רשומה" onClick={(e) => e.stopPropagation()} style={{ width: "min(480px, 92vw)" }}>
            <h3>תיקון רשומה מאושרת</h3>
            <p className="hint">הרשומה המקורית נשמרת בהיסטוריה. נוצרת רשומה חדשה (ממתינה לאישור) ותנועת התאמה בבנק.</p>
            <div className="mini-form">
              <input aria-label="משך מתוקן" className="ltr" style={{ width: 100 }} value={fix.minutes} onChange={(e) => setFix({ ...fix, minutes: e.target.value })} />
              <input aria-label="סיבת התיקון" placeholder="סיבה (חובה)" value={fix.reason} onChange={(e) => setFix({ ...fix, reason: e.target.value })} style={{ flex: 1 }} />
              <button className="btn primary" disabled={!fix.reason.trim() || !(toMin(fix.minutes) > 0)} onClick={() => { const x = fix; setFix(null); act(() => biz.correctTime(x.id, toMin(x.minutes), x.reason.trim()), "התיקון נרשם"); }}>שמור</button>
            </div>
          </div>
        </div>
      )}
      {link && (
        <div className="drawer-bg" onClick={() => setLink(null)}>
          <div ref={linkBox} className="card drawer" role="dialog" aria-modal="true" aria-label="שיוך למשימה" onClick={(e) => e.stopPropagation()} style={{ width: "min(480px, 92vw)" }}>
            <h3>שיוך {hm(link.entry.minutes)} שעות למשימה</h3>
            <p className="hint">אחרי השיוך השעות יופיעו בדוח תחת המשימה, ואפשר להחליט שם על החריגה. משימה שכבר יש לה החלטת חיוב לא מופיעה כאן.</p>
            <div className="mini-form">
              <select aria-label="משימה לשיוך" value={link.item} onChange={(e) => setLink({ ...link, item: e.target.value })} style={{ flex: 1 }}>
                <option value="">{link.items.length ? "בחר משימה…" : "אין משימה מתאימה. פתח משימה חדשה בלשונית משימות."}</option>
                {link.items.map((w) => <option key={w.item.id} value={w.item.id}>{w.item.code} {w.item.title}</option>)}
              </select>
              <button className="btn primary" disabled={!link.item} onClick={() => { const x = link; setLink(null); act(() => biz.setTimeItem(x.entry.id, Number(x.item)), "השעות שויכו למשימה"); }}>שייך</button>
              <button className="btn" onClick={() => setLink(null)}>סגירה</button>
            </div>
          </div>
        </div>
      )}
      {ledgerFor != null && <LedgerDialog id={ledgerFor} close={() => setLedgerFor(null)} act={act} />}
    </>
  );
}

const ledgerHe: Record<string, string> = { purchase: "רכישה", addition: "תוספת", deduction: "הורדה", overage: "חריגה", adjustment: "התאמה", expiry: "פקיעה", rollover: "העברה" };
function LedgerDialog({ id, close, act }: { id: number; close: () => void; act: (f: () => Promise<unknown>, ok: string) => void }) {
  const [data, setData] = useState<Awaited<ReturnType<typeof biz.ledger>> | null>(null);
  const [e, setE] = useState({ kind: "addition", hours: "", note: "" });
  useEffect(() => { biz.ledger(id).then(setData).catch(() => {}); }, [id]);
  const b = data?.balance;
  const box = useDialog(close);
  return (
    <div className="drawer-bg" onClick={close}>
      <div ref={box} className="card drawer" role="dialog" aria-modal="true" aria-label="תנועות בנק שעות" onClick={(x) => x.stopPropagation()}>
        <div className="row space"><h3>תנועות בנק שעות</h3><button className="btn" onClick={close}>סגירה</button></div>
        {b && <p>נרכש {hm(b.purchased_minutes)} · נוסף {hm(b.added_minutes)} · ירד {hm(b.deducted_minutes)} · התאמות {hm(b.adjusted_minutes)} · <strong>יתרה {hm(b.balance_minutes)}</strong> · חריגה {hm(b.overage_minutes)} · ממתין לאישור {hm(b.pending_minutes)}</p>}
        <div className="mini-form">
          <select aria-label="סוג תנועה" value={e.kind} onChange={(x) => setE({ ...e, kind: x.target.value })}><option value="addition">תוספת שעות</option><option value="adjustment">התאמה (+/-)</option></select>
          <input aria-label="שעות" className="ltr" placeholder="שעות" style={{ width: 80 }} value={e.hours} onChange={(x) => setE({ ...e, hours: x.target.value })} />
          <input aria-label="הערה" placeholder="הערה (חובה)" value={e.note} onChange={(x) => setE({ ...e, note: x.target.value })} />
          <button className="btn" disabled={!e.note.trim() || !Number(e.hours)} onClick={() => { act(() => biz.bankEntry(id, e.kind, Math.round(Number(e.hours) * 60), e.note.trim()), "נרשם"); close(); }}>הוסף</button>
        </div>
        <table style={{ marginTop: 8 }}>
          <thead><tr><th>מתי</th><th>סוג</th><th>משך</th><th>מי</th><th>הערה</th></tr></thead>
          <tbody>{data?.ledger.slice(-12).map((l) => <tr key={l.id}><td className="ltr">{l.at.slice(0, 10)}</td><td>{ledgerHe[l.kind] ?? l.kind}</td><td className="ltr">{hm(l.minutes)}</td><td>{l.actor}</td><td>{l.note ?? ""}</td></tr>)}</tbody>
        </table>
      </div>
    </div>
  );
}

// ------------------------------------------------------------------ daily timeline
function TimelineTab({ project, say }: { project: BizProject; say: (m: string) => void }) {
  const [from, setFrom] = useState(daysAgo(13));
  const [to, setTo] = useState(todayLocal());
  const [data, setData] = useState<Awaited<ReturnType<typeof biz.timeline>> | null>(null);
  const [n, setN] = useState({ day: todayLocal(), kind: "note", text: "" });
  const load = useCallback(() => { biz.timeline(project.id, from, to).then(setData).catch((e) => say(err(e))); }, [project.id, from, to]); // eslint-disable-line react-hooks/exhaustive-deps
  useEffect(() => { load(); }, [load]);
  const days = [...(data?.days ?? [])].reverse();
  const paged = usePaged(days, 92, 0);
  return (
    <>
      <div className="card mini-form">
        <label className="row" style={{ gap: 4 }}>מ־<input type="date" aria-label="מתאריך" value={from} onChange={(e) => setFrom(e.target.value)} /></label>
        <label className="row" style={{ gap: 4 }}>עד<input type="date" aria-label="עד תאריך" value={to} onChange={(e) => setTo(e.target.value)} /></label>
        <span style={{ flex: 1 }} />
        <input type="date" aria-label="יום ההערה" value={n.day} onChange={(e) => setN({ ...n, day: e.target.value })} />
        <select aria-label="סוג הערה" value={n.kind} onChange={(e) => setN({ ...n, kind: e.target.value })}><option value="note">הערה</option><option value="decision">החלטה</option><option value="risk">סיכון</option><option value="client_message">הודעה מהלקוח</option></select>
        <input aria-label="טקסט ההערה" placeholder="מה קרה היום" value={n.text} onChange={(e) => setN({ ...n, text: e.target.value })} />
        <button className="btn" disabled={!n.text.trim()} onClick={() => biz.addNote(project.id, n.day, n.kind, n.text.trim()).then(() => { setN({ ...n, text: "" }); load(); }).catch((e) => say(err(e)))}>הוסף</button>
      </div>
      <Card className="fit-card grow" title={`ציר זמן · ${project.client_name} · ${project.name}`} extra={data && <span className="hint" style={{ margin: 0 }}>{data.progress.method}</span>}>
        <div className="fit" ref={paged.ref}>
          {days.length === 0 && <Empty>אין אירועים, הערות או פעילות בתקופה.</Empty>}
          {paged.slice.map((d) => (
            <div key={d.day} className="sub-card" style={{ marginBottom: 6, height: 86, overflow: "hidden" }}>
              <div className="row space"><strong className="ltr">{d.day}</strong>
                <span className="hint" style={{ margin: 0 }}>{d.usage ? `שעות אדם ${hm(d.usage.human_minutes_approved)}${d.usage.human_minutes_pending ? ` (+${hm(d.usage.human_minutes_pending)} ממתין)` : ""} · ${d.usage.requests} בקשות AI · זמן AI ${d.usage.ai_cumulative_secs == null ? "לא ידוע" : hm(Math.round(d.usage.ai_cumulative_secs / 60))}` : "אין פעילות"}</span></div>
              <div style={{ fontSize: 13, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>
                {(d.events ?? []).map((e, i) => <span key={i}>{i ? " · " : ""}<bdi className="ltr">{e.code}</bdi> {e.to ? statusHe[e.to] ?? e.to : e.event}</span>)}
                {!d.events?.length && <span className="muted">אין שינויי מצב</span>}
              </div>
              <div className="hint" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>{(d.notes ?? []).map((x) => x.text).join(" · ")}</div>
            </div>
          ))}
        </div>
        <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
      </Card>
    </>
  );
}

// ------------------------------------------------------------------ client reports
function ReportsTab({ ov, clientId, projectId, say, openTime }: { ov: BizOverview; clientId: number | null; projectId: number | null; say: (m: string) => void; openTime: () => void }) {
  const firstOfMonth = todayLocal().slice(0, 8) + "01";
  const [r, setR] = useState({ from: firstOfMonth, to: todayLocal(), exposure: "summary" as ReportRequest["ai_exposure"], internal: false, logo: true, note: "" });
  const [kind, setKind] = useState<"summary" | "full">("summary");
  const [html, setHtml] = useState<string | null>(null);
  const [list, setList] = useState<ReportRow[]>([]);
  const client = clientId ?? ov.projects.find((p) => p.id === projectId)?.client_id ?? null;
  const req = (): ReportRequest | null => client == null ? null : ({ client_id: client, project_id: projectId, period_start: r.from, period_end: r.to, ai_exposure: r.exposure, show_internal_cost: r.internal, include_client_logo: r.logo, note: r.note.trim() || null });
  const load = useCallback(() => { biz.reports(client).then(setList).catch(() => setList([])); }, [client]);
  useEffect(() => { load(); }, [load]);
  const paged = usePaged(list, 38, 34);
  // the hours check of the report he works on: undefined = nothing was checked yet, null = the check failed
  const [hours, setHours] = useState<{ check: HoursCheck | null; id?: number } | undefined>();
  const [ask, setAsk] = useState<HoursQuestion | null>(null);
  const turn = useRef(0); // an answer that comes back after he moved on is dropped
  const look = useRef(0); // the same for a check that is only shown: it never cancels a report he asked to issue
  const issuing = useRef(false);
  useEffect(() => { turn.current++; look.current++; setHours(undefined); }, [client, projectId, r.from, r.to]);
  const toTime = { label: "מעבר לרשומות השעות", run: openTime };
  const reissue = (id: number) => ({ label: "הפקת גרסה מתוקנת", run: () => { act(async () => { const x = await biz.reissueReport(id); setHours(undefined); return x; }, (x) => { const v = x as { number: string; version: number }; return `הופקה גרסה ${v.version} של דוח ${v.number}, עם השעות שאושרו עד עכשיו. ה־PDF שלה נמצא ברשימה.`; }); } });
  const fixOf = (h: { check: HoursCheck | null; id?: number }) => (h.id == null ? toTime : h.check?.newer_version == null ? reissue(h.id) : undefined);
  /** Nothing goes out before the check. Different hours stop for a question; not known does not. */
  const checked = async (what: { id: number } | { request: ReportRequest }, label: string, go: () => void) => {
    const mine = ++turn.current;
    look.current++;
    const h = { check: await checkHours(what), id: "id" in what ? what.id : undefined };
    if (mine !== turn.current) return;
    setHours(h);
    if (h.check?.state === "differ") setAsk({ check: h.check, go: { label, run: go }, fix: fixOf(h) }); else go();
  };
  const note = async (what: { id: number } | { request: ReportRequest }) => {
    const mine = ++look.current;
    const check = await checkHours(what);
    if (mine === look.current) setHours({ check, id: "id" in what ? what.id : undefined });
  };
  const act = async (f: () => Promise<unknown>, ok: (x: unknown) => string) => { try { const x = await f(); say(ok(x)); load(); } catch (e) { say(err(e)); } };
  /** One press, one report. */
  const issue = async (q: ReportRequest) => {
    if (issuing.current) return;
    issuing.current = true;
    await act(() => biz.issueReport(q), (x) => `הופק דוח ${(x as { number: string }).number}`);
    issuing.current = false;
  };
  return (
    <>
      <Card title="הפקת דוח ללקוח" extra={<More iconOnly title="על הדוחות"><p>שני סוגים מאותם נתונים בדיוק: סיכום קצר, ודוח מלא עם כל המשימות, השעות והחלטות החיוב. בהפקה נשמרת "תמונת מצב" של הנתונים, כך שדוח שהופק לא משתנה גם אם הנתונים משתנים אחר כך. תיקון מפיק גרסה חדשה עם אותו מספר.</p><p>הדוח אינו חשבונית מס. סכומים בשקלים מוצגים רק כשיש שער ותעריף. עלות ה־AI הפנימית לא מוצגת ללקוח אלא אם סימנת זאת.</p><p>PDF נוצר בעזרת Microsoft Edge שמותקן ב־Windows, בלי שליחה לאינטרנט.</p></More>}>
        <div className="mini-form">
          <label className="row" style={{ gap: 4 }}>מ־<input type="date" aria-label="תחילת תקופה" value={r.from} onChange={(e) => setR({ ...r, from: e.target.value })} /></label>
          <label className="row" style={{ gap: 4 }}>עד<input type="date" aria-label="סוף תקופה" value={r.to} onChange={(e) => setR({ ...r, to: e.target.value })} /></label>
          <select aria-label="חשיפת AI" value={r.exposure} onChange={(e) => setR({ ...r, exposure: e.target.value as ReportRequest["ai_exposure"] })}>
            <option value="none">בלי פירוט AI</option><option value="summary">סיכום שימוש ב־AI</option><option value="detailed">פירוט AI מלא</option>
          </select>
          <label className="row" style={{ gap: 4 }}><input type="checkbox" checked={r.internal} onChange={(e) => setR({ ...r, internal: e.target.checked })} /> הצגת עלות AI פנימית</label>
          <label className="row" style={{ gap: 4 }}><input type="checkbox" checked={r.logo} onChange={(e) => setR({ ...r, logo: e.target.checked })} /> לוגו הלקוח</label>
          <input aria-label="הערה לדוח" placeholder="הערה (רשות)" value={r.note} onChange={(e) => setR({ ...r, note: e.target.value })} />
          <select aria-label="סוג תצוגה" value={kind} onChange={(e) => setKind(e.target.value as "summary" | "full")}><option value="summary">סיכום</option><option value="full">מלא</option></select>
          <button className="btn" disabled={client == null} onClick={() => { const q = req(); if (q) { biz.previewReport(q, kind).then(setHtml).catch((e) => say(err(e))); void note({ request: q }); } }}>תצוגה מקדימה</button>
          <button className="btn primary" disabled={client == null} onClick={() => { const q = req(); if (q) void checked({ request: q }, "הפקת הדוח בכל זאת", () => void issue(q)); }}>הפקת דוח</button>
        </div>
        {client == null && <p className="hint">בוחרים למעלה לקוח, ואפשר גם פרויקט.</p>}
        {hours && <HoursNote check={hours.check} fix={fixOf(hours)} />}
        {ask && <HoursDialog q={ask} onClose={() => setAsk(null)} />}
      </Card>
      <div className={`grow ${html ? "split" : ""}`} style={{ display: html ? undefined : "flex" }}>
        <Card className="fit-card" title={`דוחות שהופקו (${list.length})`} extra={<button className="btn" onClick={() => biz.openReportsFolder().catch((e) => say(err(e)))}><FolderOpen size={14} /> תיקיית דוחות</button>}>
          <div className="fit" ref={paged.ref}>
            {list.length === 0 ? <Empty>עוד לא הופקו דוחות.</Empty> : (
              <table>
                <thead><tr><th>מספר</th><th>סוג</th><th>תקופה</th><th>הופק</th><th style={{ width: 150 }}>פעולה</th></tr></thead>
                <tbody>
                  {paged.slice.map((x) => (
                    <tr key={x.id}>
                      <td className="ltr">{x.number} v{x.version}</td>
                      <td>{x.kind === "full" ? "מלא" : "סיכום"}</td>
                      <td className="ltr">{x.period_start} – {x.period_end}</td>
                      <td className="ltr">{x.created_at.slice(0, 10)}</td>
                      <td><button className="btn" onClick={() => { biz.reportHtml(x.id).then(setHtml).catch((e) => say(err(e))); void note({ id: x.id }); }}>הצגה</button> <button className="btn" onClick={() => void checked({ id: x.id }, "שמירת PDF בכל זאת", () => act(() => biz.exportReportPdf(x.id), (p) => `ה־PDF נשמר: ${p}`))}><FileDown size={14} /> PDF</button></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
        </Card>
        {html && (
          <Card className="fit-card" title="תצוגה" extra={<button className="btn" onClick={() => setHtml(null)}>סגירה</button>}>
            <iframe className="preview-frame fit" title="תצוגת דוח" sandbox="" srcDoc={html} />
          </Card>
        )}
      </div>
    </>
  );
}
