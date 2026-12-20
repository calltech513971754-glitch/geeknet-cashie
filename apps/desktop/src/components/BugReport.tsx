// "Report a bug" (owner's request 2026-12-20). The report is saved on this computer and a pre-filled GitHub issue
// opens in the browser; the person presses "Submit" there. Nothing is sent in the background.
import { Bug, Camera, ImagePlus, Send, X } from "lucide-react";
import { useEffect, useRef, useState, type ClipboardEvent } from "react";
import { createPortal } from "react-dom";
import { call, inTauri, recentErrors } from "../api";

type Sent = { folder: string; url: string; has_image: boolean };

const readFile = (f: Blob) => new Promise<string>((res, rej) => {
  const r = new FileReader();
  r.onload = () => res(String(r.result));
  r.onerror = () => rej(r.error);
  r.readAsDataURL(f);
});

export function BugReportCard() {
  const [open, setOpen] = useState(false);
  return (
    <div className="card" data-testid="bug-card">
      <h3 style={{ marginTop: 0 }}><Bug size={16} aria-hidden /> דיווח על תקלה</h3>
      <p className="hint">משהו לא עובד? ספר לנו מה קרה, ואפשר לצרף צילום של האפליקציה.</p>
      <button className="btn" onClick={() => setOpen(true)}><Bug size={15} aria-hidden /> דווח על תקלה</button>
      {open && <BugReportDialog onClose={() => setOpen(false)} />}
    </div>
  );
}

export function BugReportDialog({ onClose }: { onClose: () => void }) {
  const [what, setWhat] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const [details, setDetails] = useState(true);
  const [contact, setContact] = useState("");
  const [shooting, setShooting] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [showSent, setShowSent] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [sent, setSent] = useState<Sent | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape" && !shooting) { if (showSent !== null) setShowSent(null); else onClose(); } };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [onClose, shooting, showSent]);

  const onPaste = async (e: ClipboardEvent) => {
    const item = [...e.clipboardData.items].find((i) => i.type.startsWith("image/"));
    const f = item?.getAsFile();
    if (f) { e.preventDefault(); setImage(await readFile(f)); }
  };
  const pick = async (f?: File | null) => { if (f) setImage(await readFile(f)); };
  const shoot = async () => {
    // nothing of ours on screen while the window is copied
    setShooting(false); setCapturing(true);
    await new Promise((r) => setTimeout(r, 250));
    try { setImage(`data:image/png;base64,${await call<string>("capture_app_window")}`); setMsg(null); } catch (e) { setMsg(String(e)); }
    setCapturing(false);
  };
  const whatSent = async () => {
    try { setShowSent(await call<string>("bug_report_details", { errors: recentErrors() })); } catch (e) { setShowSent(String(e)); }
  };
  const send = async () => {
    if (!what.trim()) { setMsg("כתוב קודם מה קרה"); return; }
    setBusy(true); setMsg(null);
    try {
      const r = await call<Sent>("send_bug_report", { what, includeDetails: details, errors: details ? recentErrors() : [], contact: contact.trim() || null, image });
      setSent(r);
    } catch (e) { setMsg(String(e)); }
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
            <p><b>הדיווח נשמר ונפתח דף GitHub בדפדפן.</b> בדוק את הטקסט ולחץ שם "Submit new issue" כדי לשלוח.</p>
            {sent.has_image && <p>צילום המסך לא עובר לבד: התיקייה שלו נפתחה, גרור את screenshot.png לתוך הדיווח בדף.</p>}
            <p className="hint ltr" style={{ wordBreak: "break-all" }}>{sent.folder}</p>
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
              {image && <button className="btn" onClick={() => setImage(null)}>הסר תמונה</button>}
            </div>
            {image
              ? <img src={image} alt="התמונה שתצורף" className="bug-thumb" data-testid="bug-thumb" />
              : <p className="hint">צלם מסך: החלון הזה מתקפל, עוברים למסך שבו יש בעיה ולוחצים "צלם עכשיו". אפשר גם להדביק תמונה (Ctrl+V).</p>}

            <div className="row" style={{ gap: 8, marginTop: 6 }}>
              <label className="row" style={{ gap: 6 }}><input type="checkbox" checked={details} onChange={(e) => setDetails(e.target.checked)} /> <b>צרף פרטים טכניים</b></label>
              <button className="btn" onClick={whatSent}>מה נשלח?</button>
            </div>
            <p className="hint">גרסה, Windows והשגיאות האחרונות של האפליקציה. בלי תוכן הודעות, שמות שיחות, שמות לקוחות או מספרי טלפון.</p>

            <label className="bug-label" htmlFor="bug-contact">איך לחזור אליך (לא חובה)</label>
            <input id="bug-contact" value={contact} onChange={(e) => setContact(e.target.value)} placeholder="טלפון או מייל" />
            <p className="hint">הדיווח נפתח כדף חדש במאגר ה־GitHub של האפליקציה, שהוא ציבורי: כל מה שכתוב בו (כולל פרטי קשר ותמונה שתגרור) גלוי לכולם. שום דבר לא נשלח עד שתלחץ שם "Submit".</p>

            {msg && <div className="hint" role="alert" style={{ fontWeight: 600 }}>{msg}</div>}
            <div className="row" style={{ justifyContent: "flex-start", marginTop: 8 }}>
              <button className="btn primary" disabled={busy} onClick={send}><Send size={15} aria-hidden /> {busy ? "שומר…" : "שלח דיווח"}</button>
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
