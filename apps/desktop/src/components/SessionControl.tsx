import { ArrowLeftRight, Eraser, Pause, Play, Plus, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { api, type HandoffResult, type HandoffTarget, type SessionControls } from "../api";
import type { RequestRow } from "../types";

/** Can the app control this row's conversation? Only Claude Code (CLI or the Code tab of the
 *  desktop app) goes through the app's gate hook. */
export function controllable(r: Pick<RequestRow, "provider" | "session_id" | "channel">) {
  return r.provider === "anthropic" && !!r.session_id && (r.channel === "cli" || r.channel === "desktop");
}

export const CTL_LABEL: Record<string, string> = { pause: "מושהית", handed_off: "סגורה (קליר)", stop: "עצירה ממתינה" };

export function whyNot(r: Pick<RequestRow, "provider" | "session_id" | "channel">): string {
  if (r.provider === "anthropic" && r.channel === "browser") return "שיחה באתר claude.ai: אין דרך רשמית לעצור אותה מבחוץ. עצור אותה בכפתור העצירה באתר עצמו.";
  if (r.provider === "openai") return "Codex ו־ChatGPT לא מאפשרים לעצור שיחה מבחוץ. עצור בכלי עצמו (Esc ב־Codex).";
  if (r.provider === "xai") return "Grok Build לא מאפשר לעצור שיחה מבחוץ. עצור בכלי עצמו.";
  if (!r.session_id) return "לשורה הזו אין מזהה שיחה, ולכן אין למה לשלוח עצירה.";
  return "השיחה הזו לא עוברת דרך השער של Claude Code, ולכן אין שליטה.";
}

const TARGETS: { v: HandoffTarget; label: string }[] = [
  { v: "sonnet", label: "Claude Code על Sonnet (זול יותר)" },
  { v: "opus", label: "Claude Code על Opus" },
  { v: "codex", label: "Codex (OpenAI)" },
];

type Row = Pick<RequestRow, "provider" | "session_id" | "channel">;

export function SessionControl({ r, onChange, compact }: { r: Row; onChange?: () => void; compact?: boolean }) {
  const [ctl, setCtl] = useState<SessionControls | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [handoff, setHandoff] = useState<HandoffResult | null>(null);
  const [agent, setAgent] = useState<HandoffTarget>("sonnet");
  const load = () => api.sessionControls().then(setCtl).catch((e) => setMsg(String(e)));
  useEffect(() => { if (controllable(r)) load(); }, [r.session_id]);

  if (!controllable(r)) {
    return <div className={`session-ctl ${compact ? "compact" : ""}`}>{!compact && <strong>שליטה בשיחה</strong>}<p className="hint">אין שליטה. {whyNot(r)}</p></div>;
  }
  const sid = r.session_id!;
  const state = ctl?.sessions.find((s) => s.session_id === sid)?.state ?? null;
  const closed = state === "handed_off";
  const act = async (f: () => Promise<string>) => {
    setBusy(true);
    try { setMsg(await f()); } catch (e) { setMsg(String(e)); }
    setBusy(false);
    load(); onChange?.();
  };
  const doHandoff = (target: HandoffTarget) => act(async () => {
    const h = await api.sessionHandoff(sid, true, target);
    setHandoff(h);
    let copied = false;
    try { await navigator.clipboard.writeText(h.prompt); copied = true; } catch { /* clipboard not available */ }
    const who = target === "codex" ? "Codex" : target === "claude" ? "Claude Code" : `Claude Code (${target})`;
    return h.launched
      ? `נפתח חלון ${who} חדש${h.cwd ? " באותה תיקייה" : ""}, והוא מתחיל בקריאת סיכום ההעברה. השיחה הישנה נסגרה ולא תצרוך עוד טוקנים.`
      : `סיכום ההעברה נשמר והשיחה הישנה נסגרה. ${h.launch_error ? `לא נפתח חלון חדש (${h.launch_error}). ` : ""}פתח שיחה חדשה ב־${who} ${copied ? "והדבק את ההנחיה שהועתקה" : "והדבק את ההנחיה שלמטה"}.`;
  });
  const gateOff = ctl != null && !ctl.gate_installed;

  return (
    <div className={`session-ctl ${compact ? "compact" : ""}`}>
      {!compact && <strong>שליטה בשיחה</strong>}
      {state && <span className="badge" style={{ marginInlineStart: compact ? 0 : 8 }}>{CTL_LABEL[state]}</span>}
      {gateOff && <p className="hint" role="alert">השער של Claude Code לא מותקן, ולכן אי אפשר לעצור. הפעל "ניטור בזמן אמת" במסך הבית או בהגדרות.</p>}
      <div className="row" style={{ gap: 6, flexWrap: "wrap", marginTop: 6 }}>
        {state === "pause" ? (
          <button className="btn" disabled={busy} onClick={() => act(async () => { await api.sessionControl(sid, "resume"); return "השיחה חודשה."; })}><Play size={13} /> המשך</button>
        ) : (
          <button className="btn" disabled={busy || gateOff || closed} onClick={() => act(async () => { await api.sessionControl(sid, "pause"); return "השיחה מושהית: Claude ייעצר בצעד הבא, וכל הודעה חדשה תיחסם עד שתלחץ \"המשך\"."; })} title="חוסם את השיחה עד שתמשיך אותה"><Pause size={13} /> השהה</button>
        )}
        <button className="btn danger" disabled={busy || gateOff || closed} onClick={() => act(async () => { await api.sessionControl(sid, "stop"); return "נשלחה עצירה: Claude יעצור בצעד הבא שלו (קריאה לכלי). אפשר להמשיך לכתוב לו אחר כך כרגיל."; })} title="עוצר את התור הנוכחי בצעד הבא; השיחה נשארת פתוחה"><Square size={13} /> עצור</button>
        <button className="btn primary" disabled={busy || gateOff || closed} onClick={() => doHandoff("claude")} title="שומר סיכום, סוגר את השיחה הזו ופותח סשן Claude Code חדש שממשיך ממנה"><Plus size={13} /> סשן חדש</button>
        {closed ? (
          <button className="btn" disabled={busy} onClick={() => act(async () => { await api.sessionControl(sid, "resume"); return "השיחה הישנה נפתחה מחדש."; })}>בטל קליר</button>
        ) : (
          <button className="btn" disabled={busy || gateOff} onClick={() => act(async () => { await api.sessionControl(sid, "close"); return "השיחה הישנה נסגרה (קליר): כל הודעה או פעולה בה תיחסם, ולכן היא לא תצרוך עוד טוקנים."; })} title="סוגר את השיחה הזו לגמרי, בלי לפתוח חדשה"><Eraser size={13} /> קליר לישן</button>
        )}
      </div>
      {!closed && (
        <div className="row" style={{ gap: 6, flexWrap: "wrap", marginTop: 6 }}>
          <select value={agent} onChange={(e) => setAgent(e.target.value as HandoffTarget)} aria-label="סוכן אחר" disabled={busy || gateOff}>
            {TARGETS.map((x) => <option key={x.v} value={x.v}>{x.label}</option>)}
          </select>
          <button className="btn" disabled={busy || gateOff} onClick={() => doHandoff(agent)} title="שומר סיכום, סוגר את השיחה הזו וממשיך אותה בסוכן שבחרת"><ArrowLeftRight size={13} /> העבר לסוכן אחר</button>
        </div>
      )}
      {msg && <p className="hint" role="status" style={{ fontWeight: 600 }}>{msg}</p>}
      {handoff && !handoff.launched && <p className="hint ltr" style={{ userSelect: "text" }}>{handoff.prompt}</p>}
      {!compact && <p className="hint">עובד ב־Claude Code (טרמינל או לשונית Code באפליקציית Claude). העצירה נכנסת לתוקף בצעד הבא של Claude: אם הוא באמצע כתיבת תשובה ארוכה בלי כלים, התשובה הזו תסתיים קודם. הסיכום נבנה מקובץ השיחה במחשב, בלי מודל ובלי טוקנים.</p>}
    </div>
  );
}
