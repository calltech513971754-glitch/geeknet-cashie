// Conversations: real names (manual → source → first message → fallback), rename, search, assign to a project.
// Never merged by email, time or title: one row = one (provider, source session id).
import { Calculator, Copy, ExternalLink, Pencil } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { useSingleClick } from "../clickDelay";
import { ConvSumDialog } from "../components/ConvSum";
import { useConvMenu } from "../components/ConvMenu";
import { biz, type BizProject, type Conversation, type WorkRow } from "../bizApi";
import { Bidi, Card, Empty, Loading, More, Pager, ProviderGlyph, useSize } from "../components/common";
import { cleanName, stamp, tokens } from "../format";
import { providerName, providerTab } from "../i18n";

const srcHe: Record<Conversation["title_source"], string> = { manual: "שם ידני", source: "שם מהכלי", first_message: "מההודעה הראשונה", fallback: "שם זמני" };
const ROW_H = 46;
/** the app adds up at most this many at once */
const MAX_SUM = 200;

/** The shown name: a real one, else "project (or provider) · when it started" — never a file path or a bare id. */
export function convTitle(c: Conversation): { text: string; real: boolean } {
  const name = c.title_source === "fallback" ? null : cleanName(c.title);
  return name ? { text: name, real: true } : { text: `${c.project_name ?? c.folder ?? providerName[c.provider ?? ""] ?? "שיחה"} · ${stamp(c.created_at)}`, real: false };
}

const TOOL: Record<string, string> = { claude_code: "Claude Code", codex: "Codex", gemini_cli: "Gemini CLI" };
const toolName = (c: Conversation) => (c.tool ? TOOL[c.tool] ?? c.tool : providerName[c.provider ?? ""] ?? "כלי לא ידוע");

export function Conversations() {
  const [q, setQ] = useState("");
  const [prov, setProv] = useState("");
  const [project, setProject] = useState("");
  const [page, setPage] = useState(0);
  const [data, setData] = useState<{ items: Conversation[]; total: number }>({ items: [], total: 0 });
  const [ready, setReady] = useState(false);
  const [projects, setProjects] = useState<BizProject[]>([]);
  const [sel, setSel] = useState<Conversation | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  /** marked for the sum; kept while searching and moving between pages */
  const [marked, setMarked] = useState<string[]>([]);
  const [summing, setSumming] = useState(false);
  const mark = (ids: string[], on: boolean) => {
    const next = on ? [...new Set([...marked, ...ids])] : marked.filter((x) => !ids.includes(x));
    if (next.length > MAX_SUM) setMsg(`אפשר לחבר עד ${MAX_SUM} שיחות בסכום אחד`);
    setMarked(next.slice(0, MAX_SUM));
  };
  const allHere = data.items.length > 0 && data.items.every((c) => marked.includes(c.id));
  const click = useSingleClick();
  const menu = useConvMenu();
  const jump = (c: Conversation) => {
    click.cancel();
    if (c.provider) biz.openConversation(c.provider, c.source_session_id, c.channel).then((exact) => setMsg(biz.openedText(exact))).catch((er) => setMsg(String(er)));
    else setMsg("ספק השיחה לא ידוע, ולכן אין לאן לקפוץ");
  };
  const [ref, size] = useSize<HTMLDivElement>();
  const per = size ? Math.max(1, Math.floor((size.h - 34) / ROW_H)) : 25;

  const load = useCallback(() => {
    biz.conversations({ q: q.trim() || undefined, provider: prov || null, project_id: project ? Number(project) : null, limit: per, offset: page * per })
      .then((d) => { setData(d); setReady(true); }).catch((e) => setMsg(String(e)));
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
        <span className="hint" style={{ margin: 0 }}>{ready ? `${data.total} שיחות` : ""}</span>
        {marked.length > 0 && <button className="btn" onClick={() => setMarked([])}>ניקוי הסימון</button>}
        <button className={`btn ${marked.length ? "primary" : ""}`} onClick={() => setSumming(true)} title="מסמנים שיחות ברשימה ורואים כמה הן עלו יחד"><Calculator size={14} aria-hidden /> {marked.length ? `חישוב הסכום (${marked.length})` : "סכום של כמה שיחות"}</button>
      </div>
      <div className={`grow ${sel ? "split wide-left" : ""}`} style={{ display: sel ? undefined : "flex" }}>
        <Card className="fit-card" title={null}>
          <div className="fit" ref={ref}>
            {!ready ? <Loading /> : data.total === 0 ? <Empty>אין שיחות להצגה. שיחות מופיעות כשכלי מחובר מדווח על שיחה, למשל Claude Code,‏ Codex,‏ Antigravity CLI או Grok Build.</Empty> : (
              <table className="conv-table">
                <thead><tr><th style={{ width: "2.4rem" }}><input type="checkbox" aria-label="סימון כל השיחות בעמוד" checked={allHere} onChange={(e) => mark(data.items.map((c) => c.id), e.target.checked)} /></th><th style={{ width: "36%" }}>שיחה</th>{!sel && <th>חשבון</th>}<th>פרויקט</th><th style={{ width: 80 }}>בקשות</th><th style={{ width: 90 }}>טוקנים</th><th style={{ width: 120 }}>עודכן</th></tr></thead>
                <tbody>
                  {data.items.map((c) => (
                    <tr key={c.id} onClick={() => click.later(() => setSel(c))} onMouseDown={(e) => { if (e.detail > 1) e.preventDefault(); }} onDoubleClick={() => jump(c)} onContextMenu={menu.onContextMenu(() => jump(c))} title="לחיצה כפולה או קליק ימני: פתח את השיחה המקורית" tabIndex={0} onKeyDown={(e) => e.key === "Enter" && setSel(c)} aria-selected={sel?.id === c.id}>
                      <td onClick={(e) => e.stopPropagation()} onDoubleClick={(e) => e.stopPropagation()} onKeyDown={(e) => e.stopPropagation()}><input type="checkbox" aria-label={`סימון לסכום: ${convTitle(c).text}`} checked={marked.includes(c.id)} onChange={(e) => mark([c.id], e.target.checked)} /></td>
                      <td title={convTitle(c).text}><span className="conv-cell">{c.provider && <ProviderGlyph p={c.provider} size={18} />}<span><strong dir="auto" data-testid="conv-name">{convTitle(c).text}</strong><span className="hint"><bdi>{toolName(c)}</bdi></span></span></span></td>
                      {!sel && <td title={c.account_label ?? undefined}>{c.account_label ? <Bidi>{c.account_label}</Bidi> : <span className="muted">לא ידוע</span>}</td>}
                      <td>{c.project_name ? [c.client_name, c.project_name].filter(Boolean).join(" · ") : c.folder ? <bdi>{c.folder}</bdi> : <span className="muted">—</span>}</td>
                      <td>{c.requests.toLocaleString("en-US")}</td>
                      <td title={c.tokens_known == null ? "הכלי לא מסר מספר טוקנים" : c.tokens_known.toLocaleString("en-US")}>{c.tokens_known == null ? <span className="muted">לא ידוע</span> : <bdi>{tokens(c.tokens_known)}</bdi>}</td>
                      <td className="muted">{stamp(c.updated_at)}</td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <Pager page={page} pages={pages} label={`עמוד ${page + 1} מתוך ${pages}`} onPage={setPage} />
        </Card>
        {menu.node}
        {summing && <ConvSumDialog ids={marked} onIds={setMarked} onClose={() => setSumming(false)} />}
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
      <dl className="kv">
        <dt>שם</dt><dd><bdi>{convTitle(c).text}</bdi> <span className="badge nodot muted">{convTitle(c).real ? srcHe[c.title_source] : "אין שם, אפשר לתת כאן"}</span></dd>
        <dt>ספק / כלי</dt><dd>{c.provider ? providerTab[c.provider] ?? c.provider : "לא ידוע"}{c.tool ? <> · <Bidi>{toolName(c)}</Bidi></> : null}</dd>
        <dt>מזהה</dt><dd><Bidi>{c.source_session_id}</Bidi> <button className="btn icon-only" aria-label="העתק מזהה" onClick={() => navigator.clipboard?.writeText(c.source_session_id).then(() => onChanged("המזהה הועתק")).catch(() => {})}><Copy size={13} /></button></dd>
        <dt>טוקנים</dt><dd className="ltr">{c.tokens_known == null ? "לא ידוע" : c.tokens_known.toLocaleString("en-US")}</dd>
        <dt>התחילה</dt><dd>{stamp(c.created_at)}</dd>
        <dt>עודכנה</dt><dd>{stamp(c.updated_at)}</dd>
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
