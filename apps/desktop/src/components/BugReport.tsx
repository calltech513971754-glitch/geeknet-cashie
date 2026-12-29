// "Report a fault" (owner's requests 2026-12-20 and 2026-12-29). The report goes straight from the app to a private inbox
// and gets a number; no GitHub page, no sign-in. Sent only on the person's click. The dialog lives in App, not in a page,
// so it stays while the person goes to the screen with the problem to take a picture.
import { Bug, Camera, ImagePlus, Send, X } from "lucide-react";
import { useEffect, useRef, useState, type ClipboardEvent } from "react";
import { createPortal } from "react-dom";
import { call, inTauri, recentErrors } from "../api";
import { useT } from "../i18n";
import { useDialog } from "./common";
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
  const t = useT();
  const [what, setWhat] = useState("");
  const [image, setImage] = useState<string | null>(null);
  const [boxes, setBoxes] = useState<Box[]>([]);
  const [reference] = useState(() => crypto.randomUUID());
  const [details, setDetails] = useState(true);
  const [contact, setContact] = useState("");
  const [shooting, setShooting] = useState(false);
  const [capturing, setCapturing] = useState(false);
  const [showSent, setShowSent] = useState<string | null>(null);
  const [preview, setPreview] = useState<string | null>(null);
  const version = useRef("");
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [sent, setSent] = useState<SentReport | null>(null);
  const fileRef = useRef<HTMLInputElement>(null);

  useEffect(() => {
    if (!shooting) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape" && !e.defaultPrevented) setShooting(false); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [shooting]);
  const box = useDialog(() => outside());
  const sentBox = useDialog(() => setShowSent(null));
  // a click beside the window must not throw away what was written
  const outside = () => { if (sent || (!what.trim() && !image)) onClose(); };

  const picture = (src: string | null) => { setImage(src); setBoxes([]); };
  const onPaste = async (e: ClipboardEvent) => {
    const item = [...e.clipboardData.items].find((i) => i.type.startsWith("image/"));
    const f = item?.getAsFile();
    if (f) { e.preventDefault(); picture(await readFile(f)); }
  };
  const pick = async (f?: File | null) => {
    if (!f) return;
    if (!["image/png", "image/jpeg"].includes(f.type)) { setMsg(t("bug_bad_file")); return; }
    setMsg(null);
    picture(await readFile(f));
  };
  const shoot = async () => {
    // nothing of ours on screen while the window is copied
    setShooting(false); setCapturing(true);
    await new Promise((r) => setTimeout(r, 250));
    try { picture(`data:image/png;base64,${await call<string>("capture_app_window")}`); setMsg(null); } catch (e) { setMsg(String(e)); }
    setCapturing(false);
  };
  const whatSent = async () => {
    try {
      version.current ||= (await call<{ version: string }>("app_info")).version;
      const tech = details ? await call<string>("bug_report_details", { errors: recentErrors() }) : "";
      setPreview(image ? await flatten(image, boxes).catch(() => null) : null);
      setShowSent(tech);
    } catch (e) { setMsg(String(e)); }
  };
  const send = async () => {
    if (!what.trim()) { setMsg(t("bug_need_what")); document.getElementById("bug-what")?.focus(); return; }
    setBusy(true); setMsg(null);
    try {
      const ready = image ? await flatten(image, boxes) : null;
      const r = await call<SentReport>("send_bug_report", { what, includeDetails: details, errors: details ? recentErrors() : [], contact: contact.trim() || null, image: ready, reference });
      setSent(r);
      onSent?.();
    } catch (e) { setMsg(t("bug_failed", String(e))); }
    setBusy(false);
  };

  if (capturing) return null;
  if (shooting) {
    return createPortal(
      <div className="bug-shoot-bar" role="region" aria-label={t("bug_shoot")}>
        <span>{t("bug_shoot_bar")}</span>
        <button className="btn primary" onClick={shoot}><Camera size={16} aria-hidden /> {t("bug_shoot_now")}</button>
        <button className="btn" onClick={() => setShooting(false)}>{t("cancel")}</button>
      </div>,
      document.body,
    );
  }

  return createPortal(
    <div className="drawer-bg" onClick={outside}>
      <div ref={box} className="card drawer more-dialog bug-dialog" role="dialog" aria-modal="true" aria-label={t("bug_title")} onClick={(e) => e.stopPropagation()} onPaste={onPaste}>
        <div className="row" style={{ justifyContent: "space-between" }}>
          <h3 style={{ margin: 0 }}><Bug size={18} aria-hidden /> {t("bug_title")}</h3>
          <button className="btn icon-only" aria-label={t("close")} title={t("close")} onClick={onClose}><X size={16} aria-hidden /></button>
        </div>
        {sent ? (
          <div role="status" data-testid="bug-sent">
            <p>{t("bug_sent")} <bdi className="ltr"><strong>{sent.id}</strong></bdi></p>
            <p className="hint">{t("bug_sent_note")}</p>
            <button className="btn primary" autoFocus onClick={onClose}>{t("close")}</button>
          </div>
        ) : (
          <>
            <label className="bug-label" htmlFor="bug-what">{t("bug_what")}</label>
            <textarea id="bug-what" className="bug-what" rows={4} autoFocus value={what} onChange={(e) => setWhat(e.target.value)}
              aria-describedby={msg ? "bug-msg" : undefined} placeholder={t("bug_what_ph")} />

            <div className="bug-label">{t("bug_picture")}</div>
            <div className="row" style={{ gap: 8 }}>
              <button className="btn" disabled={!inTauri} title={!inTauri ? t("bug_shoot_off") : undefined} onClick={() => setShooting(true)}><Camera size={16} aria-hidden /> {t("bug_shoot")}</button>
              <button className="btn" onClick={() => fileRef.current?.click()}><ImagePlus size={16} aria-hidden /> {t("bug_attach")}</button>
              <input ref={fileRef} type="file" accept="image/png,image/jpeg" hidden data-testid="bug-file" onChange={(e) => pick(e.target.files?.[0])} />
              {image && <button className="btn" onClick={() => picture(null)}>{t("bug_remove")}</button>}
            </div>
            {image
              ? <PictureMask src={image} boxes={boxes} onChange={setBoxes} />
              : <p className="hint">{t("bug_shoot_help")}</p>}

            <div className="row" style={{ gap: 8, marginTop: 6 }}>
              <label className="row" style={{ gap: 6 }}><input type="checkbox" checked={details} onChange={(e) => setDetails(e.target.checked)} /> <b>{t("bug_details")}</b></label>
              <button className="btn" onClick={whatSent}>{t("bug_what_sent")}</button>
            </div>
            <p className="hint">{t("bug_details_note")}</p>

            <label className="bug-label" htmlFor="bug-contact">{t("bug_contact")}</label>
            <input id="bug-contact" value={contact} onChange={(e) => setContact(e.target.value)} dir="auto" placeholder={t("bug_contact_ph")} />
            <p className="hint">{t("bug_privacy")}</p>

            {msg && <div id="bug-msg" className="err" role="alert">{msg}</div>}
            <div className="row" style={{ justifyContent: "flex-start", marginTop: 8 }}>
              <button className="btn primary" disabled={busy} onClick={send}><Send size={16} className="flip" aria-hidden /> {t(busy ? "bug_sending" : "bug_send")}</button>
            </div>
          </>
        )}
        {showSent !== null && (
          <div ref={sentBox} className="bug-sent-box" role="dialog" aria-label={t("bug_what_sent_title")}>
            <b>{t("bug_will_attach")}</b>
            <dl className="kv">
              <dt>{t("bug_what")}</dt><dd dir="auto" style={{ whiteSpace: "pre-wrap" }}>{what.trim() || "—"}</dd>
              <dt>{t("bug_contact")}</dt><dd dir="auto">{contact.trim() || "—"}</dd>
              <dt>{t("up_version")}</dt><dd className="ltr">{version.current}</dd>
              <dt>{t("bug_details")}</dt><dd>{showSent ? <pre className="ltr-pre">{showSent}</pre> : "—"}</dd>
              <dt>{t("bug_picture")}</dt><dd>{preview ? <img src={preview} alt={t("bug_picture")} style={{ maxWidth: "100%" }} /> : "—"}</dd>
            </dl>
            <button className="btn" onClick={() => setShowSent(null)}>{t("close")}</button>
          </div>
        )}
      </div>
    </div>,
    document.body,
  );
}
