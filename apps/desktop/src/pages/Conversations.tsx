// Conversations: real names (manual → source → first message → fallback), rename, search, assign to a project.
// Never merged by email, time or title: one row = one (provider, source session id).
import { Copy, ExternalLink, Pencil } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { biz, type BizProject, type Conversation, type WorkRow } from "../bizApi";
import { Bidi, Card, Empty, More, Pager, ProviderGlyph, useSize } from "../components/common";
import { providerTab } from "../i18n";

const srcHe: Record<Conversation["title_source"], string> = { manual: "שם ידני", source: "שם מהכלי", first_message: "מההודעה הראשונה", fallback: "שם זמני" };
const ROW_H = 46;

export function Conversations() {
  const [q, setQ] = useState("");
  const [prov, setProv] = useState("");
  const [project, setProject] = useState("");
  const [page, setPage] = useState(0);
  const [data, setData] = useState<{ items: Conversation[]; total: number }>({ items: [], total: 0 });
  const [projects, setProjects] = useState<BizProject[]>([]);
  const [sel, setSel] = useState<Conversation | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [ref, size] = useSize<HTMLDivElement>();
  const per = size ? Math.max(1, Math.floor((size.h - 34) / ROW_H)) : 25;

  const load = useCallback(() => {
    biz.conversations({ q: q.trim() || undefined, provider: prov || null, project_id: project ? Number(project) : null, limit: per, offset: page * per })
      .then(setData).catch((e) => setMsg(String(e)));
  }, [q, prov, project, page, per]);
  useEffect(() => { load(); }, [load]);
  useEffect(() => { biz.overview().then((o) => setProjects(o.projects)).catch(() => {}); }, []);
  useEffect(() => { setPage(0); }, [q, prov, project]);
  const pages = Math.max(1, Math.ceil(data.total / per));

  return (
    <div className="page">
      <div className="page-head">
        <h2>שיחות</h2>
        <More iconOnly title="איך נקבע שם שיחה"><p>סדר העדיפויות: שם שנתת ידנית, אחר כך השם שהכלי עצמו מדווח (למשל Claude Code), אחר כך תקציר קצר מההודעה הראשונה (רק אם האפשרות פעילה בהגדרות ← נתונים, ונשמר רק במחשב הזה), ואם אין: ספק · פרויקט · תאריך · מזהה קצר.</p><p>שיחות לא מאוחדות לפי שם, שעה או דוא"ל: כל שורה היא שיחה אחת לפי המזהה שהכלי מדווח.</p></More>
      </div>
      {msg && <div className="banner demo" role="status">{msg}</div>}
      <div className="card mini-form">
        <input aria-label="חיפוש שיחה" placeholder="חיפוש לפי שם, פרויקט, מזהה" value={q} onChange={(e) => setQ(e.target.value)} style={{ flex: 1, minWidth: 180 }} />
        <select aria-label="ספק" value={prov} onChange={(e) => setProv(e.target.value)}>
          <option value="">כל הספקים</option>
          {Object.keys(providerTab).map((p) => <option key={p} value={p}>{providerTab[p]}</option>)}
        </select>
        <select aria-label="פרויקט" value={project} onChange={(e) => setProject(e.target.value)}>
          <option value="">כל הפרויקטים</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.client_name} · {p.name}</option>)}
        </select>
        <span className="hint" style={{ margin: 0 }}>{data.total} שיחות</span>
      </div>
      <div className={`grow ${sel ? "split wide-left" : ""}`} style={{ display: sel ? undefined : "flex" }}>
        <Card className="fit-card" title={null}>
          <div className="fit" ref={ref}>
            {data.total === 0 ? <Empty>אין שיחות להצגה. שיחות מופיעות כשכלי מדווח מזהה שיחה (Claude Code, Codex, Gemini CLI).</Empty> : (
              <table>
                <thead><tr><th style={{ width: "40%" }}>שיחה</th><th>חשבון</th><th>פרויקט</th><th style={{ width: 80 }}>בקשות</th><th style={{ width: 110 }}>עדכון</th></tr></thead>
                <tbody>
                  {data.items.map((c) => (
                    <tr key={c.id} onClick={() => setSel(c)} tabIndex={0} onKeyDown={(e) => e.key === "Enter" && setSel(c)} aria-selected={sel?.id === c.id}>
                      <td title={c.title}><span className="row" style={{ gap: 6, flexWrap: "nowrap" }}>{c.provider && <ProviderGlyph p={c.provider} size={16} />}<span style={{ overflow: "hidden", textOverflow: "ellipsis" }} className={c.title_source === "fallback" ? "muted" : ""}>{c.title}</span></span></td>
                      <td>{c.account_label ? <Bidi>{c.account_label}</Bidi> : <span className="muted">לא משויך</span>}</td>
                      <td>{c.project_name ? `${c.client_name ?? ""} · ${c.project_name}` : c.folder ? <span className="muted">{c.folder}</span> : <span className="muted">—</span>}</td>
                      <td className="ltr">{c.requests}</td>
                      <td className="ltr muted">{c.updated_at.slice(5, 16).replace("T", " ")}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <Pager page={page} pages={pages} label={`עמוד ${page + 1} מתוך ${pages}`} onPage={setPage} />
        </Card>
        {sel && <ConversationDetails c={sel} projects={projects} onClose={() => setSel(null)} onChanged={(m) => { setMsg(m); load(); }} />}
      </div>
    </div>
  );
}

function ConversationDetails({ c, projects, onClose, onChanged }: { c: Conversation; projects: BizProject[]; onClose: () => void; onChanged: (m: string) => void }) {
  const [title, setTitle] = useState(c.manual_title ?? "");
  const [proj, setProj] = useState(c.project_id ? String(c.project_id) : "");
  const [item, setItem] = useState(c.work_item_id ? String(c.work_item_id) : "");
  const [items, setItems] = useState<WorkRow[]>([]);
  useEffect(() => { setTitle(c.manual_title ?? ""); setProj(c.project_id ? String(c.project_id) : ""); setItem(c.work_item_id ? String(c.work_item_id) : ""); }, [c]);
  useEffect(() => { if (proj) biz.workItems(Number(proj), null).then(setItems).catch(() => setItems([])); else setItems([]); }, [proj]);
  const act = async (f: () => Promise<unknown>, ok: string) => { try { await f(); onChanged(ok); } catch (e) { onChanged("שגיאה: " + String(e)); } };
  return (
    <Card className="fit-card" title="פרטי שיחה" extra={<button className="btn" onClick={onClose}>סגור</button>}>
      <dl className="kv" style={{ fontSize: 13 }}>
        <dt>שם</dt><dd>{c.title} <span className="badge nodot muted">{srcHe[c.title_source]}</span></dd>
        <dt>ספק / כלי</dt><dd>{c.provider ? providerTab[c.provider] ?? c.provider : "לא ידוע"}{c.tool ? <> · <Bidi>{c.tool}</Bidi></> : null}</dd>
        <dt>מזהה</dt><dd><Bidi>{c.source_session_id}</Bidi> <button className="btn icon-only" aria-label="העתק מזהה" onClick={() => navigator.clipboard?.writeText(c.source_session_id).then(() => onChanged("המזהה הועתק")).catch(() => {})}><Copy size={13} /></button></dd>
        <dt>טוקנים</dt><dd className="ltr">{c.tokens_known == null ? "לא ידוע" : c.tokens_known.toLocaleString("he-IL")}</dd>
        <dt>נוצרה</dt><dd className="ltr">{c.created_at.slice(0, 16).replace("T", " ")}</dd>
      </dl>
      <div className="mini-form" style={{ marginTop: 8 }}>
        <input aria-label="שם ידני" placeholder="שם ידני" value={title} onChange={(e) => setTitle(e.target.value)} maxLength={120} style={{ flex: 1 }} />
        <button className="btn" onClick={() => act(() => biz.renameConversation(c.id, title.trim() || null), title.trim() ? "השם נשמר" : "השם הידני הוסר")}><Pencil size={14} /> שמור שם</button>
      </div>
      <div className="mini-form" style={{ marginTop: 6 }}>
        <select aria-label="שייך לפרויקט" value={proj} onChange={(e) => { setProj(e.target.value); setItem(""); }}>
          <option value="">ללא פרויקט</option>
          {projects.map((p) => <option key={p.id} value={p.id}>{p.client_name} · {p.name}</option>)}
        </select>
        <select aria-label="שייך למשימה" value={item} onChange={(e) => setItem(e.target.value)} disabled={!proj}>
          <option value="">ללא משימה</option>
          {items.map((w) => <option key={w.item.id} value={w.item.id}>{w.item.code} {w.item.title}</option>)}
        </select>
        <button className="btn" onClick={() => act(() => biz.assignConversation(c.id, proj ? Number(proj) : null, item ? Number(item) : null), "השיוך נשמר")}>שמור שיוך</button>
      </div>
      {c.open_url && <button className="btn outline" style={{ marginTop: 8 }} onClick={() => act(() => biz.openSafeUrl(c.open_url!), "נפתח בדפדפן")}><ExternalLink size={14} /> פתח את השיחה אצל הספק</button>}
    </Card>
  );
}
