// The reports of a customer: an internal one with everything, and a clean customer's version of the same data.
// The internal one is the default everywhere; the customer's version is always a choice of its own.
import { Eye, FileDown, FolderOpen, Images, ListChecks, Share2, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { biz, dmy, hm, todayLocal, versionHe, type BizOverview, type CustomerCheck, type CustomerOptions, type HoursCheck, type ReportKind, type ReportRequest, type ReportRow } from "../bizApi";
import { BizDialog } from "../components/BizDialog";
import { Bidi, Card, Empty, More, Pager, SubTabs, usePaged } from "../components/common";
import { LogoEditor } from "../components/LogoEditor";
import { checkHours, HoursDialog, HoursNote, type HoursQuestion } from "../components/ReportHours";
import { ReportFileDialog } from "../components/ReportShare";
import { withCuts } from "../logoCut";
import type { LogoCuts, LogoPair } from "../logoMath";

const err = (e: unknown) => "שגיאה: " + String(e).replace(/^Error:\s*/, "").replace(/^invalid:\s*/, "");
const defaults: CustomerOptions = { hours_per_task: true, dates: false, outcome: false, amounts: true, bank_balance: false, terms: true };
const optionHe: [keyof CustomerOptions, string][] = [
  ["hours_per_task", "שעות ליד כל משימה"], ["dates", "תאריך סיום"], ["outcome", "מה בוצע, בכל משימה"], ["amounts", "סכומים"], ["bank_balance", "יתרה בבנק השעות"], ["terms", "תנאים ושורת סיום של העסק"],
];
type Total = NonNullable<ReportRequest["manual_total"]>;
const signs: Record<string, string> = { ILS: "₪", USD: "$", EUR: "€" };
export const amountOk = (a: string) => /^\d{1,9}(\.\d{1,2})?$/.test(a.trim());

/** What he should see before the customer's version goes out. Empty = nothing to say. */
export function customerNotes(c: CustomerCheck, o: CustomerOptions): string[] {
  const why = { undecided: `${hm(c.undecided_minutes)} שעות חריגה עוד בלי החלטת חיוב`, no_rate: "יש שעות בלי תעריף", mixed_currency: "התעריפים במטבעות שונים" };
  return [
    ...(o.amounts && !c.total ? [`בגרסת הלקוח אין סכום לתשלום: ${c.total_missing.map((x) => why[x]).join(", ")}. אפשר להחליט על החיוב במסך "משימות", או להקליד סכום בכפתור "מה הלקוח רואה".`] : []),
    ...(c.ai_words.length ? [`בטקסט שכתבת מופיע שם של כלי AI, והלקוח יראה אותו: ${c.ai_words.join(" · ")}`] : []),
  ];
}

function CustomerOptionsDialog({ options, total, onSave, onClose }: { options: CustomerOptions; total: Total | null; onSave: (o: CustomerOptions, t: Total | null) => void; onClose: () => void }) {
  const [o, setO] = useState(options);
  const [t, setT] = useState<Total>(total ?? { amount: "", currency: "ILS" });
  const typed = t.amount.trim() !== "", bad = o.amounts && typed && !amountOk(t.amount);
  return (
    <BizDialog title="מה הלקוח רואה" onClose={onClose}>
      <p className="hint">שם העסק, הלוגואים, הלקוח, הפרויקט, התקופה, המשימות וסך השעות מופיעים תמיד. כלי AI ועלויות פנימיות לא מופיעים אף פעם.</p>
      <div className="ticks">
        {optionHe.map(([k, label]) => <label key={k} className="tick"><input type="checkbox" checked={o[k]} onChange={(e) => setO({ ...o, [k]: e.target.checked })} /> {label}</label>)}
      </div>
      {o.amounts && (
        <div className="total-by-hand">
          <label>סכום לתשלום שמקלידים ביד (רשות, לדוח הזה בלבד)
            <input dir="ltr" inputMode="decimal" value={t.amount} aria-invalid={bad} aria-describedby="total-help" onChange={(e) => setT({ ...t, amount: e.target.value.replace(/,/g, "") })} /></label>
          <label>מטבע
            <select value={t.currency} onChange={(e) => setT({ ...t, currency: e.target.value as Total["currency"] })}><option value="ILS">₪ שקל</option><option value="USD">$ דולר</option><option value="EUR">€ אירו</option></select></label>
          <p id="total-help" className="hint" role={bad ? "alert" : undefined}>{bad ? "צריך מספר חיובי עם עד שתי ספרות אחרי הנקודה, למשל 1250.50" : "כשהשדה ריק, הסכום מחושב מהשעות ומהתעריף."}</p>
        </div>
      )}
      <div className="actions">
        <button className="btn primary" disabled={bad} title={bad ? "קודם מתקנים את הסכום" : undefined} onClick={() => { onSave(o, o.amounts && typed ? { ...t, amount: t.amount.trim() } : null); onClose(); }}>שמירת האפשרויות</button>
        <button className="btn" onClick={onClose}>ביטול</button>
      </div>
    </BizDialog>
  );
}

export function ReportsTab({ ov, clientId, projectId, say, openTime }: { ov: BizOverview; clientId: number | null; projectId: number | null; say: (m: string) => void; openTime: () => void }) {
  const firstOfMonth = todayLocal().slice(0, 8) + "01";
  const [r, setR] = useState({ from: firstOfMonth, to: todayLocal(), logo: true, note: "" });
  const [kind, setKind] = useState<ReportKind>("full");
  const [options, setOptions] = useState(defaults);
  const [total, setTotal] = useState<Total | null>(null);
  const [logos, setLogos] = useState<LogoPair | null>(null);
  const [notes, setNotes] = useState<string[]>([]);
  const [open, setOpen] = useState<"options" | "logos" | null>(null);
  const [fileOf, setFileOf] = useState<ReportRow | null>(null);
  /** the document that is shown; `row` = one that was issued, so its version can't be chosen any more */
  const [html, setHtml] = useState<{ html: string; title: string; issued?: boolean } | null>(null);
  const [loading, setLoading] = useState(false);
  const [list, setList] = useState<ReportRow[]>([]);
  const client = clientId ?? ov.projects.find((p) => p.id === projectId)?.client_id ?? null;
  useEffect(() => { biz.customerOptions().then((o) => setOptions({ ...defaults, ...o }), () => {}); }, []);
  // the internal report always holds everything, so there is nothing to choose for it
  const req = (o = options, t = total, l = logos): ReportRequest | null => client == null ? null : ({
    client_id: client, project_id: projectId, period_start: r.from, period_end: r.to, ai_exposure: "detailed", show_internal_cost: true, include_client_logo: r.logo, note: r.note.trim() || null,
    customer: o, manual_total: t, logos: l,
  });
  const load = useCallback(() => { biz.reports(client).then(setList).catch(() => setList([])); }, [client]);
  useEffect(() => { load(); }, [load]);
  const paged = usePaged(list, 38, 34);
  // the hours check of the report he works on: undefined = nothing was checked yet, null = the check failed
  const [hours, setHours] = useState<{ check: HoursCheck | null; id?: number } | undefined>();
  const [ask, setAsk] = useState<HoursQuestion | null>(null);
  const turn = useRef(0); // an answer that comes back after he moved on is dropped
  const look = useRef(0); // the same for a check that is only shown: it never cancels a report he asked to issue
  const seen = useRef(0); // the same for the preview itself
  const issuing = useRef(false);
  useEffect(() => { turn.current++; look.current++; setHours(undefined); setNotes([]); }, [client, projectId, r.from, r.to]);
  // a sum typed for one report, and places for one report, do not wander to another customer or period
  useEffect(() => { setTotal(null); }, [client, projectId, r.from, r.to]);
  useEffect(() => { setLogos(null); seen.current++; setLoading(false); setHtml(null); }, [client]);
  const toTime = { label: "מעבר לרשומות השעות", run: openTime };
  const reissue = (id: number) => ({ label: "הפקת גרסה מתוקנת", run: () => { setFileOf(null); setHtml(null); act(async () => {
    const of = list.find((x) => x.id === id);
    const cuts = of && (await withCuts({ client_id: of.client_id, include_client_logo: true, logos: null, logo_cuts: undefined as LogoCuts | undefined })).logo_cuts;
    const x = await biz.reissueReport(id, cuts ?? null); setHours(undefined); return x; }, (x) => { const v = x as { number: string; version: number }; return `הופקה גרסה ${v.version} של דוח ${v.number}, עם השעות שאושרו עד עכשיו. ה־PDF שלה נמצא ברשימה. סכום ללקוח שהוקלד ביד נשאר כמו שהיה.`; }); } });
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
  const note = async (id: number) => {
    const mine = ++look.current;
    const check = await checkHours({ id });
    if (mine !== look.current) return;
    setHours({ check, id });
    setNotes([]);
  };
  const act = async (f: () => Promise<unknown>, ok: (x: unknown) => string) => { try { const x = await f(); say(ok(x)); load(); } catch (e) { say(err(e)); } };
  /** One press, one report. */
  const issue = async (q: ReportRequest) => {
    if (issuing.current) return;
    issuing.current = true;
    await act(async () => biz.issueReport(await withCuts(q)), (x) => `הופק דוח ${(x as { number: string }).number}: דוח פנימי וגרסת לקוח. שניהם ברשימה.`);
    issuing.current = false;
  };
  /** The customer's version is made in the same press, so what it says about AI is asked before and not after. */
  const [words, setWords] = useState<{ q: ReportRequest; list: string[] } | null>(null);
  const issueChecked = async (q: ReportRequest) => {
    const mine = turn.current;
    let list: string[] = [];
    try { list = (await biz.previewReport(await withCuts(q), "summary")).customer.ai_words; } catch (e) { say(err(e)); return; }
    if (mine !== turn.current) return;
    if (list.length) setWords({ q, list }); else await issue(q);
  };
  /** The document, the hours check and the notes come together, from one reading. */
  const show = async (q: ReportRequest | null, k = kind) => {
    if (!q) return;
    const mine = ++seen.current, checked = ++look.current;
    setLoading(true);
    try {
      const x = await biz.previewReport(await withCuts(q), k);
      if (mine !== seen.current) return;
      setHtml({ html: x.html, title: k === "full" ? "תצוגה: דוח פנימי, לא לשליחה ללקוח" : "תצוגה: מה הלקוח רואה" });
      if (checked === look.current) { setHours({ check: x.hours }); setNotes(customerNotes(x.customer, q.customer ?? defaults)); }
    } catch (e) { if (mine === seen.current) { setHtml(null); say(err(e)); } }
    if (mine === seen.current) setLoading(false);
  };
  const pick = (k: ReportKind) => { setKind(k); if (html || loading) void show(req(), k); };
  const pdf = (x: ReportRow) => void checked({ id: x.id }, "שמירת PDF בכל זאת", () => void act(() => biz.exportReportPdf(x.id), (p) => { setFileOf(x); return `ה־PDF נשמר: ${p}`; }));
  // each stands in one place at a time: beside the document while it is open, and otherwise in the form
  const versions = <SubTabs label="איזו גרסה להציג" tabs={[["full", "פנימי"], ["summary", "ללקוח"]]} value={kind} onChange={pick} />;
  const about = <>
    {hours && <HoursNote check={hours.check} fix={fixOf(hours)} />}
    {notes.map((n) => <p key={n} className="badge warn customer-note" role="status">{n}</p>)}
  </>;
  const close = () => { seen.current++; setLoading(false); setHtml(null); };
  return (
    <>
      <Card title="דוח חדש" extra={<More iconOnly title="על הדוחות"><p>כל הפקה שומרת שני מסמכים מאותם נתונים. הדוח הפנימי מפרט הכול: משימות, שעות, החלטות חיוב, ועבודת ה־AI לפי כלי עם השווי שלה. גרסת הלקוח נקייה: משימות, מצב, שעות וסכום לתשלום, בלי כלי AI ובלי עלויות פנימיות.</p><p>בהפקה נשמרת תמונת מצב, ולכן דוח שהופק לא משתנה גם אם הנתונים משתנים אחר כך. תיקון מפיק גרסה חדשה עם אותו מספר. הדוח אינו חשבונית מס.</p><p>ה־PDF נוצר בעזרת Microsoft Edge שמותקן ב־Windows, בלי שליחה לאינטרנט. משתפים קובץ רק אחרי שפתחת ואישרת אותו.</p></More>}>
        <div className="mini-form">
          <label className="row" style={{ gap: 4 }}>מ־<input type="date" aria-label="תחילת תקופה" value={r.from} onChange={(e) => setR({ ...r, from: e.target.value })} /></label>
          <label className="row" style={{ gap: 4 }}>עד<input type="date" aria-label="סוף תקופה" value={r.to} onChange={(e) => setR({ ...r, to: e.target.value })} /></label>
          <button className="btn" onClick={() => setOpen("options")}><ListChecks aria-hidden /> מה הלקוח רואה</button>
          <button className="btn" disabled={client == null} title={client == null ? "קודם בוחרים לקוח" : undefined} onClick={() => setOpen("logos")}><Images aria-hidden /> עריכת הלוגואים</button>
          <label className="row" style={{ gap: 4 }}><input type="checkbox" checked={r.logo} onChange={(e) => setR({ ...r, logo: e.target.checked })} /> לוגו הלקוח</label>
          <input aria-label="הערה לדוח הפנימי" placeholder="הערה פנימית (רשות)" value={r.note} onChange={(e) => setR({ ...r, note: e.target.value })} />
          {!html && versions}
          <button className="btn" disabled={client == null} title={client == null ? "קודם בוחרים לקוח" : undefined} aria-busy={loading} onClick={() => void show(req())}><Eye aria-hidden /> {loading ? "מכין תצוגה…" : "תצוגה מקדימה"}</button>
          <button className="btn primary" disabled={client == null} title={client == null ? "קודם בוחרים לקוח" : undefined} onClick={() => { const q = req(); if (q) void checked({ request: q }, "הפקת הדוח בכל זאת", () => void issueChecked(q)); }}>הפקת דוח</button>
        </div>
        {client == null && <p className="hint">בוחרים למעלה לקוח, ואפשר גם פרויקט.</p>}
        {total && <p className="hint">סכום ללקוח שהוקלד ביד: <Bidi>{total.amount} {signs[total.currency]}</Bidi></p>}
        {logos && <p className="hint">מקום הלוגואים שונה לדוח הזה בלבד. <button className="btn quiet" onClick={() => setLogos(null)}>חזרה למקום השמור</button></p>}
        {!html && about}
      </Card>
      <div className="grow" style={{ display: "flex" }}>
        <Card className="fit-card" title={`דוחות שהופקו (${list.length})`} extra={<button className="btn" onClick={() => biz.openReportsFolder().catch((e) => say(err(e)))}><FolderOpen size={14} /> תיקיית דוחות</button>}>
          <div className="fit" ref={paged.ref}>
            {list.length === 0 ? <Empty>עוד לא הופקו דוחות.</Empty> : (
              <table className="reports-table">
                <thead><tr><th>מספר</th><th className="c-kind">גרסה</th><th>תקופה</th><th className="c-made">הופק</th><th className="c-do">פעולה</th></tr></thead>
                <tbody>
                  {paged.slice.map((x) => (
                    <tr key={x.id}>
                      <td><Bidi>{x.number} v{x.version}</Bidi></td>
                      <td>{versionHe(x)}</td>
                      <td title={`${dmy(x.period_start)} עד ${dmy(x.period_end)}`}><Bidi>{dmy(x.period_start)}</Bidi> עד <Bidi>{dmy(x.period_end)}</Bidi></td>
                      <td><Bidi>{dmy(x.created_at)}</Bidi></td>
                      <td><span className="row-actions">
                        <button className="btn" onClick={() => { const mine = ++seen.current; setLoading(false); biz.reportHtml(x.id).then((h) => { if (mine === seen.current) setHtml({ html: h, title: `דוח ${x.number}, גרסה ${x.version}: ${versionHe(x)}`, issued: true }); }).catch((e) => say(err(e))); void note(x.id); }}>הצגה</button>
                        <button className="btn" title="שמירת PDF. שמירה חדשה מבטלת אישור קודם." onClick={() => pdf(x)}><FileDown size={14} aria-hidden /> PDF</button>
                        <button className="btn" aria-label={`אישור ושיתוף ${x.number} ${versionHe(x)}`} disabled={!x.pdf_path} title={x.pdf_path ? "אישור ושיתוף" : "קודם שומרים PDF"} onClick={() => setFileOf(x)}><Share2 aria-hidden /> <span className="share-word">שיתוף</span></button>
                      </span></td>
                    </tr>
                  ))}
                </tbody>
              </table>
            )}
          </div>
          <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
        </Card>
      </div>
      {html && (
        <BizDialog title={html.title} onClose={close} className="report-view">
          <div className="report-view-bar">
            {!html.issued && <>
              {versions}
              <button className="btn" onClick={() => setOpen("options")}><ListChecks aria-hidden /> מה הלקוח רואה</button>
              <button className="btn" onClick={() => setOpen("logos")}><Images aria-hidden /> עריכת הלוגואים</button>
            </>}
            <button className="btn end" onClick={close}><X aria-hidden /> סגירת התצוגה</button>
          </div>
          {about}
          <iframe className="preview-frame" title="תצוגת דוח" sandbox="" srcDoc={html.html} aria-busy={loading} />
        </BizDialog>
      )}
      {open === "options" && <CustomerOptionsDialog options={options} total={total} onClose={() => setOpen(null)} onSave={(o, t) => { setOptions(o); setTotal(t); biz.setCustomerOptions(o).catch((e) => say(err(e))); if (html) { setKind("summary"); void show(req(o, t), "summary"); } }} />}
      {open === "logos" && client != null && <LogoEditor clientId={client} start={logos} onClose={() => setOpen(null)} onSaved={(l) => { setLogos(l); if (html) void show(req(options, total, l)); }} />}
      {fileOf && <ReportFileDialog row={fileOf} onClose={() => setFileOf(null)} check={(go) => void checked({ id: fileOf.id }, "שיתוף בכל זאת", go)} />}
      {words && (
        <BizDialog title="הלקוח יראה שם של כלי AI" role="alertdialog" onClose={() => setWords(null)}>
          <p>הטקסטים האלה מופיעים בגרסת הלקוח:</p>
          <ul>{words.list.map((x) => <li key={x}><bdi>{x}</bdi></li>)}</ul>
          <div className="actions">
            <button className="btn primary" autoFocus onClick={() => setWords(null)}>חזרה לתיקון</button>
            <button className="btn" onClick={() => { const { q } = words; setWords(null); void issue(q); }}>הפקת הדוח בכל זאת</button>
          </div>
        </BizDialog>
      )}
      {ask && <HoursDialog q={ask} onClose={() => setAsk(null)} />}
    </>
  );
}
