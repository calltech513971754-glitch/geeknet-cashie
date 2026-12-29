// A printed report on its way out: open it, approve exactly that file, and only then share. The app sends nothing by
// itself: it opens a WhatsApp chat or a mail draft, and the person presses send there.
import { Check, FileText, FolderOpen, Mail, MessageCircle, Share2 } from "lucide-react";
import { useEffect, useState } from "react";
import { biz, versionOf, type Prepared, type ReportFile, type ReportRow, type ShareDraft } from "../bizApi";
import { BizDialog } from "./BizDialog";
import { Bidi, Loading, SubTabs } from "./common";

type Channel = "whatsapp" | "mail";
const err = (e: unknown) => String(e).replace(/^Error:\s*/, "").replace(/^invalid:\s*/, "");
const what = { internal: "הדוח הפנימי, עם עלויות", customer: "גרסת הלקוח", old: "דוח שהופק לפני שהייתה גרסת לקוח נפרדת. ייתכן שיש בו פרטי AI" };

/** `check` runs the hours check and then goes on (or stops for a question). */
export function ReportFileDialog({ row, check, onClose }: { row: ReportRow; check: (go: () => void) => void; onClose: () => void }) {
  const [file, setFile] = useState<ReportFile | null>(null);
  const [draft, setDraft] = useState<ShareDraft | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const version = versionOf(row);
  const run = async (f: () => Promise<ReportFile>) => { setMsg(null); try { setFile(await f()); } catch (e) { setMsg(err(e)); biz.reportFile(row.id).then(setFile, () => {}); } };
  useEffect(() => { void run(() => biz.reportFile(row.id)); }, [row.id]); // eslint-disable-line react-hooks/exhaustive-deps
  const folder = () => biz.openReportsFolder().catch((e) => setMsg(err(e)));
  const share = () => check(() => { biz.shareDraft(row.id).then(setDraft, (e) => setMsg(err(e))); });
  const step = !file?.file ? "קובץ ה־PDF לא נמצא. סוגרים ולוחצים שוב על PDF."
    : file.approved ? "הקובץ אושר ואפשר לשתף אותו. שמירה חדשה של ה־PDF מבטלת את האישור."
    : file.opened ? "הקובץ נפתח. אם הכול נכון, מאשרים אותו."
    : "קודם פותחים את ה־PDF ובודקים אותו. אחרי האישור אפשר לשתף.";
  return (
    <BizDialog title="קובץ הדוח" onClose={onClose}>
      <div className="report-file">
        <Bidi>{file?.file ?? `${row.number} v${row.version}`}</Bidi>
        <span className={`badge ${version === "customer" ? "ok" : "warn"}`}>{what[version]}</span>
      </div>
      {file ? <p role="status">{step}</p> : <Loading />}
      {msg && <p role="alert">{msg}</p>}
      {draft && file?.approved ? <ShareForm row={row} draft={draft} folder={folder} /> : (
        <div className="actions">
          <button className={`btn ${file?.file && !file.opened ? "primary" : ""}`} disabled={!file?.file} onClick={() => void run(() => biz.openReportPdf(row.id))}><FileText aria-hidden /> פתיחת ה־PDF</button>
          <button className={`btn ${file?.opened && !file.approved ? "primary" : ""}`} disabled={!file?.opened || file.approved} title={file?.approved ? "הקובץ כבר אושר" : file?.opened ? undefined : "קודם פותחים את ה־PDF"} onClick={() => void run(() => biz.approveReportPdf(row.id))}><Check aria-hidden /> אישור הקובץ</button>
          <button className={`btn ${file?.approved ? "primary" : ""}`} disabled={!file?.approved} title={file?.approved ? undefined : "אפשר לשתף רק קובץ שאושר"} onClick={share}><Share2 aria-hidden /> שיתוף</button>
          <button className="btn" onClick={folder}><FolderOpen aria-hidden /> פתיחת התיקייה</button>
        </div>
      )}
      <div className="actions"><button className="btn" onClick={onClose}>סגירה</button></div>
    </BizDialog>
  );
}

function ShareForm({ row, draft, folder }: { row: ReportRow; draft: ShareDraft; folder: () => void }) {
  const [channel, setChannel] = useState<Channel>("whatsapp");
  const [to, setTo] = useState<Record<Channel, string>>({ whatsapp: draft.phone ?? "", mail: draft.email ?? "" });
  const [subject, setSubject] = useState(draft.subject);
  const [text, setText] = useState(draft.text);
  const [warned, setWarned] = useState(false);
  const [busy, setBusy] = useState(false);
  const [bad, setBad] = useState<string | null>(null);
  const [done, setDone] = useState<Prepared | null>(null);
  const mail = channel === "mail";
  // whatever he changes after the warning asks for it again
  const touch = <T,>(set: (v: T) => void) => (v: T) => { set(v); setWarned(false); setBad(null); setDone(null); };
  const go = async () => {
    if (!draft.customer && !warned) { setWarned(true); return; }
    setBusy(true);
    setBad(null);
    try { setDone(await biz.shareReport({ id: row.id, channel, to: to[channel].trim(), subject, text, internalOk: !draft.customer && warned })); } catch (e) { setBad(err(e)); }
    setBusy(false);
    setWarned(false);
  };
  return (
    <>
    {/* outside the form: a tab is a button, and inside it would submit */}
    <SubTabs label="דרך השיתוף" tabs={[["whatsapp", "WhatsApp"], ["mail", "מייל"]]} value={channel} onChange={touch(setChannel)} />
    <form className="share-form" onSubmit={(e) => { e.preventDefault(); void go(); }}>
      <label>{mail ? "כתובת מייל (אפשר להשאיר ריק ולבחור בתוכנת המייל)" : "טלפון (אפשר להשאיר ריק ולבחור איש קשר ב־WhatsApp)"}
        <input dir="ltr" type={mail ? "text" : "tel"} inputMode={mail ? "email" : "tel"} value={to[channel]} aria-invalid={bad != null} aria-describedby={bad ? "share-bad" : undefined} onChange={(e) => touch(setTo)({ ...to, [channel]: e.target.value })} /></label>
      {mail && <label>נושא<input dir="auto" value={subject} maxLength={200} onChange={(e) => touch(setSubject)(e.target.value)} /></label>}
      <label>הודעה<textarea dir="auto" rows={4} value={text} onChange={(e) => touch(setText)(e.target.value)} /></label>
      <p className="hint">האפליקציה לא שולחת כלום. {mail ? "נפתחת טיוטה בתוכנת המייל עם הקובץ המצורף, ולוחצים שם על שליחה." : "נפתח צ׳אט ב־WhatsApp, מדביקים בו את הקובץ ולוחצים שם על שליחה."}</p>
      {warned && <p className="badge bad share-warn" role="alert">{versionOf(row) === "old" ? "זה דוח ישן, וייתכן שיש בו עלויות ופרטי AI. לשתף אותו בכל זאת?" : "זה הדוח הפנימי, עם עלויות. לשתף אותו בכל זאת?"}</p>}
      {bad && <p id="share-bad" role="alert">{bad}</p>}
      {done && (
        <div className="share-done" role="status">
          {mail
            ? done.opened ? <p>הטיוטה נפתחה בתוכנת המייל. בודקים את הנמען ולוחצים שם על שליחה. אם ההודעה נפתחה לקריאה בלבד, מצרפים את ה־PDF מהתיקייה להודעה חדשה.</p>
              : <p>תוכנת המייל לא נפתחה{done.reason ? `: ${done.reason}` : ""}. הטיוטה וה־PDF שמורים בתיקיית הדוחות, ואפשר לצרף את ה־PDF ביד.</p>
            : <>
                {done.opened ? null : <p>WhatsApp לא נפתח{done.reason ? `: ${done.reason}` : ""}. אפשר לפתוח אותו ביד.</p>}
                {done.copied ? <p>הקובץ הועתק. בצ׳אט לוחצים <Bidi>Ctrl+V</Bidi>, רואים שהקובץ הנכון מצורף, ולוחצים על שליחה.</p>
                  : <p>הקובץ לא הועתק{done.reason ? `: ${done.reason}` : ""}. פותחים את התיקייה וגוררים את ה־PDF לצ׳אט.</p>}
              </>}
          <button type="button" className="btn" onClick={folder}><FolderOpen aria-hidden /> פתיחת התיקייה</button>
        </div>
      )}
      <div className="actions">
        <button type="submit" className={`btn ${warned ? "danger solid" : "primary"}`} disabled={busy}>
          {mail ? <Mail aria-hidden /> : <MessageCircle aria-hidden />} {warned ? "שיתוף הדוח הפנימי בכל זאת" : mail ? "פתיחת טיוטת מייל" : "העתקת הקובץ ופתיחת WhatsApp"}
        </button>
        {warned && <button type="button" className="btn" onClick={() => setWarned(false)}>ביטול</button>}
      </div>
    </form>
    </>
  );
}
