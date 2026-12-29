// "Report a fault" (owner's requests 2026-12-20 and 2026-12-29). The report goes straight from the app to a private inbox
// and gets a number; no GitHub page, no sign-in. Sent only on the person's click. The dialog lives in App, not in a page,
// so it stays while the person goes to the screen with the problem to take a picture.
import { Bug, Camera, ImagePlus, Send, X } from "lucide-react";
import { useEffect, useRef, useState, type ClipboardEvent } from "react";
import { createPortal } from "react-dom";
import { call, inTauri, recentErrors } from "../api";
import { flatten, PictureMask, type Box } from "./PictureMask";

export type SentReport = { id: string; at: string; what: string; has_image: boolean };
export const sentReports = () => call<SentReport[]>("sent_bug_reports");

const readFile = (f: Blob) => new Promise<string>((res, rej) => {
  const r = new FileReader();
  r.onload = () => res(String(r.result));
  r.onerror = () => rej(r.error);
  r.readAsDataURL(f);
});

export function BugReportDialog({ onClose, onSent }: { onClose: () => void; onSent?: () => void }) {
  const [what, setWhat] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const [boxes, setBoxes] = useState<Box[]>([]);
  const [reference] = useState(() => crypto.randomUUID());
  const [details, setDetails] = useState(true);
  const [contact, setContact] = useState("");
  const [shooting, setShooting] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [showSent, setShowSent] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [sent, setSent] = useState<SentReport | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape" && !shooting) { if (showSent !== null) setShowSent(null); else onClose(); } };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose, shooting, showSent]);

  const picture = (src: string | null) => { setImage(src); setBoxes([]); };
  const onPaste = async (e: ClipboardEvent) => {
    const item = [...e.clipboardData.items].find((i) => i.type.startsWith("image/"));
    const f = item?.getAsFile();
    if (f) { e.preventDefault(); picture(await readFile(f)); }
  };
  const pick = async (f?: File | null) => { if (f) picture(await readFile(f)); };
  const shoot = async () => {
    // nothing of ours on screen while the window is copied
    setShooting(false); setCapturing(true);
    await new Promise((r) => setTimeout(r, 250));
    try { picture(`data:image/png;base64,${await call<string>("capture_app_window")}`); setMsg(null); } catch (e) { setMsg(String(e)); }
    setCapturing(false);
  };
  const whatSent = async () => {
    try { setShowSent(await call<string>("bug_report_details", { errors: recentErrors() })); } catch (e) { setShowSent(String(e)); }
  };
  const send = async () => {
    if (!what.trim()) { setMsg("כתוב קודם מה קרה"); return; }
    setBusy(true); setMsg(null);
    try {
      const ready = image ? await flatten(image, boxes) : null;
      const r = await call<SentReport>("send_bug_report", { what, includeDetails: details, errors: details ? recentErrors() : [], contact: contact.trim() || null, image: ready, reference });
      setSent(r);
      onSent?.();
    } catch (e) { setMsg(`הדיווח לא נשלח: ${String(e)}. מה שכתבת נשאר כאן, ואפשר לשלוח שוב.`); }
    setBusy(false);
  };

  if (capturing) return null;
  if (shooting) {
    return createPortal(
      <div className="bug-shoot-bar" role="dialog" aria-label="צילום מסך">
        <span>עבור למסך שבו יש בעיה ולחץ "צלם עכשיו"</span>
        <button className="btn primary" onClick={shoot}><Camera size={15} aria-hidden /> צלם עכשיו</button>
        <button className="btn" onClick={() => setShooting(false)}>ביטול</button>
      </div>,
      document.body,
    );
  }

  return createPortal(
    <div className="drawer-bg" onClick={onClose}>
      <div className="card drawer more-dialog bug-dialog" role="dialog" aria-modal="true" aria-label="דיווח על תקלה" onClick={(e) => e.stopPropagation()} onPaste={onPaste}>
        <div className="row" style={{ justifyContent: "space-between" }}>
          <h3 style={{ margin: 0 }}><Bug size={17} aria-hidden /> דיווח על תקלה</h3>
          <button className="btn icon-only" aria-label="סגור" onClick={onClose}><X size={16} /></button>
        </div>
        {sent ? (
          <div role="status" data-testid="bug-sent">
            <p><b>הדיווח נשלח.</b> המספר שלו: <bdi className="ltr"><strong>{sent.id}</strong></bdi></p>
            <p className="hint">הוא נשמר גם ברשימה שבמסך תמיכה. הדיווחים נבדקים כל לילה ב־00:00.</p>
            <button className="btn primary" autoFocus onClick={onClose}>סגור</button>
          </div>
        ) : (
          <>
            <label className="bug-label" htmlFor="bug-what">מה קרה?</label>
            <textarea id="bug-what" className="bug-what" rows={4} autoFocus value={what} onChange={(e) => setWhat(e.target.value)}
              placeholder="לדוגמה: לחצתי על שליחה, ההודעה לא יצאה והופיעה שגיאה..." />

            <div className="bug-label"><Camera size={14} aria-hidden /> צילום של האפליקציה</div>
            <div className="row" style={{ gap: 8 }}>
              <button className="btn" disabled={!inTauri} title={!inTauri ? "זמין רק באפליקציה במחשב" : undefined} onClick={() => setShooting(true)}><Camera size={15} aria-hidden /> צלם מסך באפליקציה</button>
              <button className="btn" onClick={() => fileRef.current?.click()}><ImagePlus size={15} aria-hidden /> צרף תמונה</button>
              <input ref={fileRef} type="file" accept="image/png,image/jpeg" hidden data-testid="bug-file" onChange={(e) => pick(e.target.files?.[0])} />
              {image && <button className="btn" onClick={() => picture(null)}>הסר תמונה</button>}
            </div>
            {image
              ? <PictureMask src={image} boxes={boxes} onChange={setBoxes} />
              : <p className="hint">צלם מסך: החלון הזה מתקפל, עוברים למסך שבו יש בעיה ולוחצים "צלם עכשיו". אפשר גם להדביק תמונה (Ctrl+V).</p>}

            <div className="row" style={{ gap: 8, marginTop: 6 }}>
              <label className="row" style={{ gap: 6 }}><input type="checkbox" checked={details} onChange={(e) => setDetails(e.target.checked)} /> <b>צרף פרטים טכניים</b></label>
              <button className="btn" onClick={whatSent}>מה נשלח?</button>
            </div>
            <p className="hint">גרסה, Windows והשגיאות האחרונות של האפליקציה. בלי תוכן הודעות, שמות שיחות, שמות לקוחות או מספרי טלפון.</p>

            <label className="bug-label" htmlFor="bug-contact">איך לחזור אליך (לא חובה)</label>
            <input id="bug-contact" value={contact} onChange={(e) => setContact(e.target.value)} placeholder="טלפון או מייל" />
            <p className="hint">הדיווח נשלח ל־GeekNet, למאגר פרטי: מה שכתוב כאן, התמונה והפרטים הטכניים אם סומנו. הוא נמחק אחרי 180 יום. שום דבר לא נשלח לפני הלחיצה על "שליחת הדיווח".</p>

            {msg && <div className="hint" role="alert" style={{ fontWeight: 600 }}>{msg}</div>}
            <div className="row" style={{ justifyContent: "flex-start", marginTop: 8 }}>
              <button className="btn primary" disabled={busy} onClick={send}><Send size={15} aria-hidden /> {busy ? "שולח…" : "שליחת הדיווח"}</button>
            </div>
          </>
        )}
        {showSent !== null && (
          <div className="bug-sent-box" role="dialog" aria-label="מה נשלח">
            <b>זה מה שיצורף:</b>
            <pre className="ltr-pre">{showSent}</pre>
            <button className="btn" onClick={() => setShowSent(null)}>סגור</button>
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
