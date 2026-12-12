import { Info } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { createPortal } from "react-dom";
import { api } from "../api";
import { Card } from "../components/common";
import { defaultLoopSettings, loadLoopSettings, playSiren, saveLoopSettings, type LoopSettings } from "../components/LoopGuard";
import type { AppInfo } from "../types";

type Plan = Awaited<ReturnType<typeof api.claudeTelemetryPlan>>;
type CodexPlan = Awaited<ReturnType<typeof api.codexTelemetryPlan>>;

type SettingsTab = "connect" | "alerts" | "general" | "local" | "data";
const tabs: [SettingsTab, string][] = [["connect", "חיבור כלים"], ["alerts", "התראת לולאה"], ["general", "כללי ועצירה"], ["local", "שרתים מקומיים"], ["data", "נתונים וגיבוי"]];

/** Long explanations open in a dialog, so every tab fits the minimum window (1024x680) without scrolling.
 *  Portal: .card has backdrop-filter, which would trap a fixed-position dialog inside the card. */
function More({ title, children }: { title: string; children: ReactNode }) {
  const [open, setOpen] = useState(false);
  useEffect(() => {
    if (!open) return;
    const esc = (e: KeyboardEvent) => { if (e.key === "Escape") setOpen(false); };
    window.addEventListener("keydown", esc);
    return () => window.removeEventListener("keydown", esc);
  }, [open]);
  return (
    <>
      <button className="btn" onClick={() => setOpen(true)} aria-label={`מידע נוסף: ${title}`}><Info size={15} aria-hidden /> מידע נוסף</button>
      {open && createPortal(
        <div className="drawer-bg" onClick={() => setOpen(false)}>
          <div className="card drawer more-dialog" role="dialog" aria-modal="true" aria-label={title} onClick={(e) => e.stopPropagation()}>
            <h3>{title}</h3>
            {children}
            <button className="btn primary" autoFocus onClick={() => setOpen(false)}>הבנתי</button>
          </div>
        </div>,
        document.body,
      )}
    </>
  );
}

export function Settings({ info, reload }: { info: AppInfo | null; reload: () => void }) {
  const [plan, setPlan] = useState<Plan | null>(null);
  const [codex, setCodex] = useState<CodexPlan | null>(null);
  const [planErr, setPlanErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [tab, setTab] = useState<SettingsTab>("connect");
  const [days, setDays] = useState("180");
  const [confirmPurge, setConfirmPurge] = useState(false);
  const [names, setNames] = useState<boolean | null>(null);
  const [loop, setLoop] = useState<LoopSettings>(loadLoopSettings);
  const setL = (p: Partial<LoopSettings>) => { const n = { ...loop, ...p }; setLoop(n); saveLoopSettings(n); };
  const num = (v: string) => (/^\d+$/.test(v) ? Number(v) : 0);
  const run = async (f: () => Promise<unknown>, ok: (r: unknown) => string) => {
    try { setMsg(ok(await f())); } catch (e) { setMsg("שגיאה: " + String(e)); }
    reload();
  };
  useEffect(() => {
    if (info && !info.preview) {
      api.claudeTelemetryPlan().then((p) => { setPlan(p); setPlanErr(null); }).catch((e) => setPlanErr(String(e)));
      api.codexTelemetryPlan().then(setCodex).catch((e) => setMsg(String(e)));
    }
    api.getSessionNames().then(setNames).catch(() => setNames(null));
  }, [info]);

  return (
    <>
      <div className="page-head"><h2>הגדרות</h2></div>
      <div className="card tabs settings-tabs" role="tablist" aria-label="קטגוריות הגדרות">
        {tabs.map(([k, label]) => (
          <button key={k} role="tab" aria-selected={tab === k} className={`tab ${tab === k ? "active" : ""}`} onClick={() => { setTab(k); setMsg(null); setConfirmPurge(false); }}>{label}</button>
        ))}
      </div>
      {msg && <div className="banner demo" role="status">{msg}</div>}
      {tab === "general" && <Card title="מצב נתונים">
        <div className="row">
          <button className={`btn ${info?.demo ? "" : "primary"}`} disabled={info?.preview || !info?.demo} onClick={() => run(() => api.setDemoMode(false), () => "עברת לנתונים אמיתיים")}>נתונים אמיתיים</button>
          <button className={`btn ${info?.demo ? "primary" : ""}`} disabled={info?.preview || info?.demo} onClick={() => run(() => api.setDemoMode(true), () => "מצב הדגמה: מסד נתונים נפרד, מסומן בכל מסך")}>מצב הדגמה</button>
        </div>
        <p className="hint">מצב הדגמה משתמש בקובץ נתונים נפרד ואינו מערבב דוגמאות עם נתונים אמיתיים.</p>
      </Card>}
      {tab === "local" && <Card title="Collector מקומי" extra={info?.collector.running ? <span className="badge ok">פועל</span> : <span className="badge bad">לא פועל</span>}>
        {info?.collector.error && <div className="err">{info.collector.error}</div>}
        <dl className="kv">
          <dt>כתובת</dt><dd className="ltr">{info?.collector.addr ?? "—"} (127.0.0.1 בלבד, דורש אסימון)</dd>
          <dt>אסימון</dt><dd>{info?.collector.token_persisted ? "נשמר במאגר האישורים של מערכת ההפעלה" : "זמני — מאגר האישורים לא זמין; לא נשמר בקובץ"}</dd>
          <dt>סטטיסטיקה</dt><dd className="ltr">{info?.collector_health ? Object.entries(info.collector_health).map(([k, v]) => `${k}=${v}`).join(" · ") : "—"}</dd>
        </dl>
      </Card>}
      {tab === "local" && <Card title="Gateway מקומי ל־API" extra={<div className="row">{info?.gateway?.running ? <span className="badge ok">פועל</span> : <span className="badge bad">לא פועל</span>}<More title="Gateway מקומי ל־API"><p>אופציונלי: כלי שמכוון לכתובת הזו שולח דרכה את בקשות ה־API. המפתח שלך עובר כמו שהוא לשרת הרשמי של הספק ואינו נשמר. השימוש נמדד מהתשובה האמיתית, וחסם תקציב קשיח ומתג העצירה נבדקים לפני שהבקשה יוצאת. נשמרים רק מזהים, מודל, טוקנים ועלות, בלי תוכן. בזרם של OpenAI Chat השימוש ידוע רק אם הלקוח ביקש stream_options.include_usage, אחרת הוא יוצג כ"לא ידוע".</p></More></div>}>
        {info?.gateway?.error && <div className="err">{info.gateway.error}</div>}
        <dl className="kv">
          <dt>Claude / Anthropic</dt><dd className="ltr">ANTHROPIC_BASE_URL=http://127.0.0.1:{info?.gateway?.port ?? 47822}/anthropic</dd>
          <dt>OpenAI</dt><dd className="ltr">OPENAI_BASE_URL=http://127.0.0.1:{info?.gateway?.port ?? 47822}/openai/v1</dd>
          <dt>Gemini</dt><dd className="ltr">http://127.0.0.1:{info?.gateway?.port ?? 47822}/gemini (GOOGLE_GEMINI_BASE_URL / base_url)</dd>
          <dt>Grok / xAI</dt><dd className="ltr">base_url=http://127.0.0.1:{info?.gateway?.port ?? 47822}/xai/v1</dd>
          <dt>סטטיסטיקה</dt><dd className="ltr">{info?.gateway_stats ? Object.entries(info.gateway_stats).map(([k, v]) => `${k}=${v}`).join(" · ") : "—"}</dd>
        </dl>
      </Card>}
      {tab === "connect" && <Card title="Claude Code — טלמטריה רשמית" extra={<More title="Claude Code — טלמטריה רשמית">{plan && <p>קובץ ההגדרות: <span className="ltr">{plan.path}</span></p>}<p>נכתבים רק בלוק env, hook של SessionStart (לזיהוי תיקיית הפרויקט) ושורת סטטוס (statusLine) בקובץ ההגדרות של המשתמש (Claude Code מתעלם ממשתני OTEL בהגדרות פרויקט). שורת הסטטוס מריצה סקריפט קטן שנכתב ליד הקובץ ושולח ל־collector המקומי רק את אחוז הניצול של המנוי, מועד האיפוס, שם השיחה והמודל, ומציגה אותם בתחתית Claude Code. תוכן prompts נשאר כבוי.</p></More>}>
        {plan ? (
          <>
            {plan.conflicts.length > 0 ? (
              <div className="err">קיים יעד טלמטריה אחר ({plan.conflicts.map((c) => `${c.key}=${c.existing}`).join(", ")}). לא נחליף אותו בשקט.</div>
            ) : plan.changed_keys.length === 0 ? <div className="okmsg">כבר מוגדר</div> : <div>יתווספו: <span className="ltr">{plan.changed_keys.join(", ")}</span></div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={plan.conflicts.length > 0 || plan.changed_keys.length === 0 || !plan.token_persisted}
                title={plan.conflicts.length > 0 ? "קיים יעד טלמטריה אחר" : plan.changed_keys.length === 0 ? "כבר מוגדר, אין מה לשנות" : !plan.token_persisted ? "מאגר האישורים של Windows לא זמין, ולכן ההגדרה לא תשרוד הפעלה מחדש" : undefined} onClick={() => run(() => api.claudeTelemetryApply(false), (r) => `עודכן. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>{plan.changed_keys.length > 0 && plan.changed_keys.every((k) => k.startsWith("hooks.")) ? "הפעל זיהוי פרויקטים (עם גיבוי)" : "הגדר ניטור וזיהוי פרויקטים (עם גיבוי)"}</button>
              {plan.conflicts.length > 0 && <button className="btn danger" onClick={() => run(() => api.claudeTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים (עם גיבוי)</button>}
            </div>
            {plan.statusline_conflict && (
              <div className="row" style={{ marginTop: 8 }}>
                <div className="err" style={{ flex: 1 }}>יש לך כבר שורת סטטוס (statusLine) משלך ב־Claude Code. לא נחליף אותה בשקט, ולכן מכסת המנוי ושמות השיחות לא ייאספו.</div>
                <button className="btn danger" onClick={() => run(() => api.claudeTelemetryApply(true), () => "שורת הסטטוס הוחלפה בשל GeekNet_Cashier; הקובץ הקודם גובה")}>החלף בשורת הסטטוס שלנו (עם גיבוי)</button>
              </div>
            )}
            <p className="hint">הפעל מחדש את Claude Code לאחר השינוי.</p>
          </>
        ) : planErr ? <div className="err">לא ניתן לקרוא את הגדרות Claude Code: {planErr}</div> : <p className="hint">{info?.preview ? "זמין באפליקציה בלבד" : "טוען..."}</p>}
      </Card>}
      {tab === "data" && <Card title="שמות שיחות">
        <label className="row" style={{ gap: 8 }}>
          <input type="checkbox" checked={names ?? true} disabled={names == null} onChange={(e) => run(async () => { await api.setSessionNames(e.target.checked); setNames(e.target.checked); }, () => e.target.checked ? "שמות שיחות יישמרו ויוצגו" : "שמות שיחות חדשים לא יישמרו")} />
          שמור והצג את שם השיחה (כפי ש־Claude Code קורא לה) ליד כל בקשה
        </label>
        <p className="hint">שם השיחה עלול לרמוז על התוכן שלה. הוא נשמר רק במחשב הזה, ונכלל ביצוא CSV. כיבוי עוצר שמירה של שמות חדשים; שמות שכבר נשמרו נמחקים יחד עם הנתונים במחיקה לפי תאריך.</p>
      </Card>}
      {tab === "connect" && <Card title="OpenAI Codex CLI (GPT) — טלמטריה רשמית" extra={<More title="OpenAI Codex CLI (GPT) — טלמטריה רשמית">{codex && <p>קובץ ההגדרות: <span className="ltr">{codex.path}</span></p>}<p>כך נספרים טוקנים של GPT מ־Codex CLI (גם בחשבון ChatGPT וגם במפתח API). תוכן prompts נשאר כבוי. שימוש באתר או באפליקציית ChatGPT אינו מדווח טוקנים: הוא נמדד רק דרך התוסף לדפדפן (חלקי) או דרך ה־gateway / ייבוא חיוב של מפתח Admin.</p></More>}>
        {codex ? (
          <>
            {codex.conflict ? <div className="err">ב־Codex מוגדר יעד טלמטריה אחר (<span className="ltr">{codex.conflict}</span>). לא נחליף אותו בשקט.</div>
              : !codex.changed ? <div className="okmsg">כבר מוגדר</div> : <div>יתווסף בלוק <span className="ltr">[otel]</span> שמפנה ל־collector המקומי</div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={!!codex.conflict || !codex.changed || !codex.token_persisted} onClick={() => run(() => api.codexTelemetryApply(false), (r) => `עודכן. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>הגדר (עם גיבוי)</button>
              {codex.conflict && <button className="btn danger" onClick={() => run(() => api.codexTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים (עם גיבוי)</button>}
            </div>
            <p className="hint">הפעל מחדש את Codex לאחר השינוי. האתר והאפליקציה של ChatGPT לא מדווחים טוקנים.</p>
          </>
        ) : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>}
      {tab === "alerts" && <Card title="התראת לולאה (סוכן ששורף טוקנים)">
        <div className="form">
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" checked={loop.enabled} onChange={(e) => setL({ enabled: e.target.checked })} /> התראה פעילה</label>
          <label>אורך הסירנה (שניות)<input className="ltr" style={{ width: 90 }} value={loop.sirenSecs} onChange={(e) => setL({ sirenSecs: Math.min(60, num(e.target.value)) })} /></label>
          <label>עצירה אוטומטית אחרי (שניות, 0 = לעולם לא)<input className="ltr" style={{ width: 90 }} value={loop.autoStopSecs} onChange={(e) => setL({ autoStopSecs: Math.min(3600, num(e.target.value)) })} /></label>
          <label>סף טוקנים ב־5 דקות (0 = כבוי)<input className="ltr" style={{ width: 130 }} value={loop.burnTokens} onChange={(e) => setL({ burnTokens: num(e.target.value) })} /></label>
          <label>אחרי "זה בסדר", לא להתריע שוב (דקות)<input className="ltr" style={{ width: 90 }} value={loop.snoozeMins} onChange={(e) => setL({ snoozeMins: Math.max(1, num(e.target.value)) })} /></label>
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" checked={loop.dnd} onChange={(e) => setL({ dnd: e.target.checked })} /> נא לא להפריע (DND): בלי סירנה, החלון והספירה נשארים</label>
          <div className="row">
            <button className="btn" onClick={() => playSiren(loop.sirenSecs)} disabled={loop.sirenSecs === 0}>השמע סירנה לבדיקה</button>
            <button className="btn" onClick={() => { setLoop(defaultLoopSettings); saveLoopSettings(defaultLoopSettings); }}>ברירת מחדל</button>
          </div>
        </div>
        <p className="hint">סוכן נחשב "בלולאה" כשאותה בקשה נשלחת 4 פעמים או יותר ב־5 דקות, כשיש 5 שגיאות או ניסיונות חוזרים, או כשהוא עובר את סף הטוקנים. יופיע חלון קופץ עם סירנה וספירה לאחור, ובסופה הסוכן נעצר מייד. אפשר ללחוץ "עצור מייד" או "זה בסדר, שימשיך". חל על סוכנים שהופעלו מתוך האפליקציה (רק אותם ניתן לעצור).</p>
      </Card>}
      {tab === "general" && <Card title="עצירה כללית">
        <div className="row">
          <button className={`btn ${info?.kill_switch ? "primary" : "danger"}`} onClick={() => run(() => api.setKillSwitch(!info?.kill_switch), (n) => info?.kill_switch ? "מתג העצירה כובה" : `מתג העצירה הופעל; נעצרו ${n} פעילויות מנוהלות`)}>
            {info?.kill_switch ? "כבה מתג עצירה" : "הפעל מתג עצירה (Kill switch)"}
          </button>
          <span className="hint">חוסם הפעלות חדשות ושמירות תקציב, ועוצר פעילויות שבבעלות המערכת בלבד. לא נוגע ב־WSL, Docker או תהליכים אחרים.</span>
        </div>
      </Card>}
      {tab === "data" && <Card title="פרטיות, שמירה וגיבוי">
        <div className="row">
          <button className="btn" onClick={() => run(() => api.backupNow(), (p) => `גיבוי נשמר: ${p}`)} disabled={info?.preview}>גבה עכשיו</button>
          <label className="row">מחק היסטוריה ישנה מ־<input style={{ width: 80 }} className="ltr" value={days} onChange={(e) => { setDays(e.target.value); setConfirmPurge(false); }} /> ימים</label>
          <button className="btn danger" disabled={info?.preview || !/^\d+$/.test(days)} onClick={() => setConfirmPurge(true)}>מחק…</button>
        </div>
        {confirmPurge && (
          <div className="row" role="alertdialog" aria-label="אישור מחיקת היסטוריה" style={{ marginTop: 10 }}>
            <strong className="err">למחוק לצמיתות את כל הרשומות שישנות מ־{days} ימים?</strong>
            <button className="btn danger" onClick={() => { setConfirmPurge(false); void run(() => api.purge(Number(days)), (n) => `נמחקו ${n} רשומות`); }}>כן, מחק לצמיתות</button>
            <button className="btn" autoFocus onClick={() => setConfirmPurge(false)}>ביטול</button>
          </div>
        )}
        <p className="hint">הנתונים נשמרים מקומית בלבד ({info?.data_dir}). גיבוי אינו כולל מפתחות — הם במאגר האישורים של מערכת ההפעלה. סגירת החלון מסתירה אותו למגש; הניטור ממשיך עד "יציאה מלאה" בתפריט המגש.</p>
      </Card>}
    </>
  );
}
