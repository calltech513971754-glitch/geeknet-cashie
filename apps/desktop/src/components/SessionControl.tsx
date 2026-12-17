import { Pause, Play, Send, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type HandoffResult, type SessionControls } from "../api";
import type { RequestRow } from "../types";

/** Can the app control this row's conversation? Only Claude Code (CLI or the Code tab of the
 *  desktop app) goes through the app's gate hook. */
export function controllable(r: Pick<RequestRow, "provider" | "session_id" | "channel">) {
  return r.provider === "anthropic" && !!r.session_id && (r.channel === "cli" || r.channel === "desktop");
}

export const CTL_LABEL: Record<string, string> = { pause: "מושהית", handed_off: "הועברה לסשן חדש", stop: "עצירה ממתינה" };

function whyNot(r: RequestRow): string {
  if (r.provider === "anthropic" && r.channel === "browser") return "שיחה באתר claude.ai: אין דרך רשמית לעצור אותה מבחוץ. עצור אותה בכפתור העצירה באתר עצמו.";
  if (r.provider === "openai") return "Codex ו־ChatGPT לא מאפשרים לעצור שיחה מבחוץ. עצור בכלי עצמו (Esc ב־Codex).";
  if (r.provider === "xai") return "Grok Build לא מאפשר לעצור שיחה מבחוץ. עצור בכלי עצמו.";
  if (!r.session_id) return "לשורה הזו אין מזהה שיחה, ולכן אין למה לשלוח עצירה.";
  return "השיחה הזו לא עוברת דרך השער של Claude Code, ולכן אין שליטה.";
}

export function SessionControl({ r, onChange }: { r: RequestRow; onChange?: () => void }) {
  const [ctl, setCtl] = useState<SessionControls | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [handoff, setHandoff] = useState<HandoffResult | null>(null);
  const load = () => api.sessionControls().then(setCtl).catch((e) => setMsg(String(e)));
  useEffect(() => { if (controllable(r)) load(); }, [r.session_id]);

  if (!controllable(r)) {
    return <div className="session-ctl"><strong>שליטה בשיחה</strong><p className="hint">אין שליטה. {whyNot(r)}</p></div>;
  }
  const sid = r.session_id!;
  const state = ctl?.sessions.find((s) => s.session_id === sid)?.state ?? null;
  const act = async (f: () => Promise<string>) => {
    setBusy(true);
    try { setMsg(await f()); } catch (e) { setMsg(String(e)); }
    setBusy(false);
    load(); onChange?.();
  };
  const doHandoff = () => act(async () => {
    const h = await api.sessionHandoff(sid, true);
    setHandoff(h);
    let copied = false;
    try { await navigator.clipboard.writeText(h.prompt); copied = true; } catch { /* clipboard not available */ }
    return h.launched
      ? `נפתח חלון Claude Code חדש${h.cwd ? " באותה תיקייה" : ""}, והוא מתחיל בקריאת סיכום ההעברה. השיחה הישנה נסגרה ולא תצרוך עוד טוקנים.`
      : `סיכום ההעברה נשמר והשיחה הישנה נסגרה. ${h.launch_error ? `לא נפתח חלון חדש (${h.launch_error}). ` : ""}פתח שיחה חדשה ב־Claude Code ${copied ? "והדבק את ההנחיה שהועתקה" : "והדבק את ההנחיה שלמטה"}.`;
  });
  const gateOff = ctl != null && !ctl.gate_installed;

  return (
    <div className="session-ctl">
      <strong>שליטה בשיחה</strong>
      {state && <span className="badge" style={{ marginInlineStart: 8 }}>{CTL_LABEL[state]}</span>}
      {gateOff && <p className="hint" role="alert">השער של Claude Code לא מותקן, ולכן אי אפשר לעצור. הפעל "ניטור בזמן אמת" במסך הבית או בהגדרות.</p>}
      <div className="row" style={{ gap: 8, flexWrap: "wrap", marginTop: 6 }}>
        <button className="btn danger" disabled={busy || gateOff || state === "handed_off"} onClick={() => act(async () => { await api.sessionControl(sid, "stop"); return "נשלחה עצירה: Claude יעצור בצעד הבא שלו (קריאה לכלי). אפשר להמשיך לכתוב לו אחר כך כרגיל."; })} title="עוצר את התור הנוכחי בצעד הבא; השיחה נשארת פתוחה"><Square size={13} /> עצור עכשיו</button>
        {state === "pause" ? (
          <button className="btn" disabled={busy} onClick={() => act(async () => { await api.sessionControl(sid, "resume"); return "השיחה חודשה."; })}><Play size={13} /> המשך שיחה</button>
        ) : (
          <button className="btn" disabled={busy || gateOff || state === "handed_off"} onClick={() => act(async () => { await api.sessionControl(sid, "pause"); return "השיחה מושהית: Claude ייעצר בצעד הבא, וכל הודעה חדשה תיחסם עד שתלחץ \"המשך שיחה\"."; })} title="חוסם את השיחה עד שתמשיך אותה"><Pause size={13} /> השהה</button>
        )}
        {state === "handed_off" ? (
          <button className="btn" disabled={busy} onClick={() => act(async () => { await api.sessionControl(sid, "resume"); return "השיחה הישנה נפתחה מחדש."; })}>בטל סגירה</button>
        ) : (
          <button className="btn primary" disabled={busy || gateOff} onClick={doHandoff} title="שומר סיכום, סוגר את השיחה הזו ופותח סשן חדש שממשיך ממנה"><Send size={13} /> העבר לסשן חדש</button>
        )}
      </div>
      {msg && <p className="hint" role="status" style={{ fontWeight: 600 }}>{msg}</p>}
      {handoff && (
        <p className="hint ltr" style={{ userSelect: "text" }}>{handoff.prompt}</p>
      )}
      <p className="hint">עובד ב־Claude Code (טרמינל או לשונית Code באפליקציית Claude). העצירה נכנסת לתוקף בצעד הבא של Claude: אם הוא באמצע כתיבת תשובה ארוכה בלי כלים, התשובה הזו תסתיים קודם. הסיכום נבנה מקובץ השיחה במחשב, בלי מודל ובלי טוקנים.</p>
    </div>
  );
}
