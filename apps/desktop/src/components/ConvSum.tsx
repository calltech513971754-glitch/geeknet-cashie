// The sum of several conversations together (owner's request 2026-12-29). Real API cost and the estimate for work that a
// monthly plan already covers are two different things: always apart, never added to one number.
import { Calculator, Trash2 } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { biz, type ConvSum as Sum, type SavedSum, type SumResult } from "../bizApi";
import { tokens } from "../format";
import { Loading, ProviderGlyph, useDialog } from "./common";

export const usd = (v: string | null) => (v == null ? null : Number(v) > 0 && Number(v) < 0.01 ? "<$0.01" : `$${Number(v).toLocaleString("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 })}`);
export const Cost = ({ v, none, about = "" }: { v: string | null; none: string; about?: string }) => (v == null ? <span className="muted">{none}</span> : <bdi className="ltr">{about}{usd(v)}</bdi>);

/** `api` none = there was no API use; `estimate` none = there was none, or nothing had a known price. */
export const estNone = (s: Sum) => (s.requests_without_cost > 0 ? "לא ידוע" : "אין");

export function ConvSumDialog({ ids: first, onClose, onIds }: { ids: string[]; onClose: () => void; onIds: (ids: string[]) => void }) {
  const [ids, setIds] = useState(first);
  const [open, setOpen] = useState<SavedSum | null>(null);
  const [res, setRes] = useState<SumResult | null>(null);
  const [saved, setSaved] = useState<SavedSum[]>([]);
  const [name, setName] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [ask, setAsk] = useState<string | null>(null);
  const saving = useRef(false);
  const box = useDialog(onClose);
  const loadSaved = useCallback(() => biz.savedSums().then(setSaved).catch((e) => setErr(String(e))), []);
  useEffect(() => { void loadSaved(); }, [loadSaved]);
  useEffect(() => {
    let live = true;
    setRes(null); // numbers never stand under the name of another calculation
    if (!ids.length) return;
    biz.conversationSum(ids).then((r) => { if (live) { setRes(r); setErr(null); } }).catch((e) => { if (live) setErr(String(e)); });
    return () => { live = false; };
  }, [ids]);
  const change = (next: string[]) => { setIds(next); if (!open) onIds(next); setMsg(null); };
  const save = async (asNew: boolean) => {
    if (saving.current) return;
    saving.current = true;
    setErr(null);
    try {
      const s = await biz.saveSum(asNew ? null : open?.id ?? null, name.trim(), ids);
      setOpen(s); setMsg(`"${s.name}" נשמר`); await loadSaved();
    } catch (e) { setErr(String(e)); }
    saving.current = false;
  };
  const remove = async (id: string) => {
    try { await biz.deleteSum(id); if (open?.id === id) { setOpen(null); setName(""); } setAsk(null); await loadSaved(); } catch (e) { setErr(String(e)); }
  };
  const t = res?.total;
  const gone = res ? ids.length - res.rows.length : 0;
  return createPortal(
    <div className="drawer-bg" onClick={onClose}>
      <div ref={box} className="card drawer sum-dialog" role="dialog" aria-modal="true" aria-label="סכום של כמה שיחות" onClick={(e) => e.stopPropagation()} data-testid="conv-sum">
        <h3><Calculator size={18} aria-hidden /> {open ? <>סכום השיחות: <bdi>{open.name}</bdi></> : "סכום של כמה שיחות"}</h3>
        {saved.length > 0 && (
          <div className="sum-saved" role="group" aria-label="חישובים שמורים">
            <span className="hint">חישובים שמורים:</span>
            {saved.map((s) => ask === s.id
              ? <span key={s.id} className="row" style={{ gap: 4 }}>למחוק את <bdi>{s.name}</bdi>? <button className="btn danger" onClick={() => remove(s.id)}>מחיקה</button><button className="btn" onClick={() => setAsk(null)}>ביטול</button></span>
              : <span key={s.id} className="sum-chip"><button className={`btn ${open?.id === s.id ? "active" : ""}`} aria-pressed={open?.id === s.id} onClick={() => { setOpen(s); setIds(s.conversations); setName(s.name); setMsg(null); }}><bdi>{s.name}</bdi> ({s.conversations.length})</button><button className="btn icon-only" aria-label={`מחיקת ${s.name}`} title="מחיקת החישוב" onClick={() => setAsk(s.id)}><Trash2 size={13} aria-hidden /></button></span>)}
          </div>
        )}
        {!ids.length ? <p className="hint">עוד לא נבחרו שיחות. סוגרים את החלון ומסמנים שיחות ברשימה, או פותחים חישוב שמור.</p> : !t ? (err ? null : <Loading />) : (
          <>
            <div className="sum-totals">
              <div><span className="hint">עלות API אמיתית</span><strong><Cost v={t.api_usd} none="אין" /></strong></div>
              <div><span className="hint">אומדן לשימוש במנוי</span><strong><Cost v={t.estimate_usd} none={estNone(t)} about="≈" /></strong></div>
              <div><span className="hint">טוקנים</span><strong>{t.tokens == null ? <span className="muted">לא ידוע</span> : <bdi>{tokens(t.tokens)}</bdi>}</strong></div>
              <div><span className="hint">בקשות</span><strong>{t.requests.toLocaleString("en-US")}</strong></div>
            </div>
            <p className="hint">האומדן הוא מה שאותו שימוש היה עולה במחירי API. במנוי חודשי הוא כלול במחיר המנוי, ולכן הוא לא חיוב נוסף ולא מתווסף לעלות האמיתית.</p>
            {(t.requests_without_cost > 0 || t.requests_without_tokens > 0) && <p className="hint">{[t.requests_without_cost > 0 ? `בקשות בלי מחיר ידוע: ${t.requests_without_cost.toLocaleString("en-US")}` : null, t.requests_without_tokens > 0 ? `בקשות בלי ספירת טוקנים: ${t.requests_without_tokens.toLocaleString("en-US")}` : null].filter(Boolean).join(" · ")}. הנתון החסר לא נכלל בסכום.</p>}
            {gone > 0 && <p className="hint">{gone === 1 ? "שיחה אחת כבר לא קיימת באפליקציה, ולא נכללת" : `${gone} שיחות כבר לא קיימות באפליקציה, ולא נכללות`} בסכום.</p>}
            <div className="sum-scroll">
              <table>
                <thead><tr><th>שיחה</th><th style={{ width: "5rem" }}>בקשות</th><th style={{ width: "5.5rem" }}>טוקנים</th><th style={{ width: "6.5rem" }}>API אמיתי</th><th style={{ width: "6.5rem" }}>אומדן</th><th style={{ width: "3rem" }}><span className="sr-only">הסרה</span></th></tr></thead>
                <tbody>{res!.rows.map((r) => (
                  <tr key={r.id}>
                    <td title={r.title}><span className="conv-cell">{r.provider && <ProviderGlyph p={r.provider} size={16} />}<strong dir="auto">{r.title}</strong></span></td>
                    <td>{r.sum.requests.toLocaleString("en-US")}</td>
                    <td>{r.sum.tokens == null ? <span className="muted">לא ידוע</span> : <bdi>{tokens(r.sum.tokens)}</bdi>}</td>
                    <td><Cost v={r.sum.api_usd} none="אין" /></td>
                    <td><Cost v={r.sum.estimate_usd} none={estNone(r.sum)} about="≈" /></td>
                    <td><button className="btn icon-only" aria-label={`הסרת ${r.title} מהסכום`} title="הסרה מהסכום" onClick={() => change(ids.filter((x) => x !== r.id))}><Trash2 size={13} aria-hidden /></button></td>
                  </tr>
                ))}</tbody>
              </table>
            </div>
            <div className="mini-form">
              <label className="row" style={{ gap: 6, flex: 1 }}>שם לחישוב <input value={name} maxLength={80} onChange={(e) => setName(e.target.value)} style={{ flex: 1 }} /></label>
              {open && <button className="btn" disabled={!name.trim()} onClick={() => save(false)}>שמירת השינויים</button>}
              <button className="btn" disabled={!name.trim()} onClick={() => save(true)}>{open ? "שמירה כחישוב חדש" : "שמירת החישוב"}</button>
            </div>
          </>
        )}
        {msg && <p role="status">{msg}</p>}
        {err && <div className="err" role="alert">{err}</div>}
        <button className="btn primary" style={{ marginTop: 12 }} onClick={onClose}>סגירה</button>
      </div>
    </div>,
    document.body,
  );
}
