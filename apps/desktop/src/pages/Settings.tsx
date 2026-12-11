import { useEffect, useState } from "react";
import { api } from "../api";
import { Card } from "../components/common";
import type { AppInfo } from "../types";

type Plan = Awaited<ReturnType<typeof api.claudeTelemetryPlan>>;

export function Settings({ info, reload }: { info: AppInfo | null; reload: () => void }) {
  const [plan, setPlan] = useState<Plan | null>(null);
  const [planErr, setPlanErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [days, setDays] = useState("180");
  const run = async (f: () => Promise<unknown>, ok: (r: unknown) => string) => {
    try { setMsg(ok(await f())); } catch (e) { setMsg("שגיאה: " + String(e)); }
    reload();
  };
  useEffect(() => { if (info && !info.preview) api.claudeTelemetryPlan().then((p) => { setPlan(p); setPlanErr(null); }).catch((e) => setPlanErr(String(e))); }, [info]);

  return (
    <>
      <div className="page-head"><h2>הגדרות</h2></div>
      {msg && <div className="banner demo" role="status">{msg}</div>}
      <Card title="מצב נתונים">
        <div className="row">
          <button className={`btn ${info?.demo ? "" : "primary"}`} disabled={info?.preview || !info?.demo} onClick={() => run(() => api.setDemoMode(false), () => "עברת לנתונים אמיתיים")}>נתונים אמיתיים</button>
          <button className={`btn ${info?.demo ? "primary" : ""}`} disabled={info?.preview || info?.demo} onClick={() => run(() => api.setDemoMode(true), () => "מצב הדגמה: מסד נתונים נפרד, מסומן בכל מסך")}>מצב הדגמה</button>
        </div>
        <p className="hint">מצב הדגמה משתמש בקובץ נתונים נפרד ואינו מערבב דוגמאות עם נתונים אמיתיים.</p>
      </Card>
      <Card title="Collector מקומי">
        <dl className="kv">
          <dt>מצב</dt><dd>{info?.collector.running ? <span className="badge ok">פועל</span> : <span className="badge bad">לא פועל</span>} {info?.collector.error}</dd>
          <dt>כתובת</dt><dd className="ltr">{info?.collector.addr ?? "—"} (127.0.0.1 בלבד, דורש אסימון)</dd>
          <dt>אסימון</dt><dd>{info?.collector.token_persisted ? "נשמר במאגר האישורים של מערכת ההפעלה" : "זמני — מאגר האישורים לא זמין; לא נשמר בקובץ"}</dd>
          <dt>סטטיסטיקה</dt><dd className="ltr">{info?.collector_health ? Object.entries(info.collector_health).map(([k, v]) => `${k}=${v}`).join(" · ") : "—"}</dd>
        </dl>
      </Card>
      <Card title="Gateway מקומי ל־API">
        <dl className="kv">
          <dt>מצב</dt><dd>{info?.gateway?.running ? <span className="badge ok">פועל</span> : <span className="badge bad">לא פועל</span>} {info?.gateway?.error}</dd>
          <dt>Claude / Anthropic</dt><dd className="ltr">ANTHROPIC_BASE_URL=http://127.0.0.1:{info?.gateway?.port ?? 47822}/anthropic</dd>
          <dt>OpenAI</dt><dd className="ltr">OPENAI_BASE_URL=http://127.0.0.1:{info?.gateway?.port ?? 47822}/openai/v1</dd>
          <dt>Gemini</dt><dd className="ltr">http://127.0.0.1:{info?.gateway?.port ?? 47822}/gemini (GOOGLE_GEMINI_BASE_URL / base_url)</dd>
          <dt>Grok / xAI</dt><dd className="ltr">base_url=http://127.0.0.1:{info?.gateway?.port ?? 47822}/xai/v1</dd>
          <dt>סטטיסטיקה</dt><dd className="ltr">{info?.gateway_stats ? Object.entries(info.gateway_stats).map(([k, v]) => `${k}=${v}`).join(" · ") : "—"}</dd>
        </dl>
        <p className="hint">אופציונלי: כלי שמכוון לכתובת הזו שולח דרכה את בקשות ה־API. המפתח שלך עובר כמו שהוא לשרת הרשמי של הספק ואינו נשמר. השימוש נמדד מהתשובה האמיתית, וחסם תקציב קשיח ומתג העצירה נבדקים לפני שהבקשה יוצאת. נשמרים רק מזהים, מודל, טוקנים ועלות, בלי תוכן. בזרם של OpenAI Chat השימוש ידוע רק אם הלקוח ביקש stream_options.include_usage, אחרת הוא יוצג כ"לא ידוע".</p>
      </Card>
      <Card title="Claude Code — טלמטריה רשמית">
        {plan ? (
          <>
            <p className="hint ltr">{plan.path}</p>
            {plan.conflicts.length > 0 ? (
              <div className="err">קיים יעד טלמטריה אחר ({plan.conflicts.map((c) => `${c.key}=${c.existing}`).join(", ")}). לא נחליף אותו בשקט.</div>
            ) : plan.changed_keys.length === 0 ? <div className="okmsg">כבר מוגדר</div> : <div>יתווספו: <span className="ltr">{plan.changed_keys.join(", ")}</span></div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={plan.conflicts.length > 0 || plan.changed_keys.length === 0 || !plan.token_persisted}
                title={plan.conflicts.length > 0 ? "קיים יעד טלמטריה אחר" : plan.changed_keys.length === 0 ? "כבר מוגדר, אין מה לשנות" : !plan.token_persisted ? "מאגר האישורים של Windows לא זמין, ולכן ההגדרה לא תשרוד הפעלה מחדש" : undefined} onClick={() => run(() => api.claudeTelemetryApply(false), (r) => `עודכן. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>{plan.changed_keys.length > 0 && plan.changed_keys.every((k) => k.startsWith("hooks.")) ? "הפעל זיהוי פרויקטים (עם גיבוי)" : "הגדר ניטור וזיהוי פרויקטים (עם גיבוי)"}</button>
              {plan.conflicts.length > 0 && <button className="btn danger" onClick={() => run(() => api.claudeTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים (עם גיבוי)</button>}
            </div>
            <p className="hint">נכתבים רק בלוק env ו־hook של SessionStart (לזיהוי תיקיית הפרויקט) בקובץ ההגדרות של המשתמש (Claude Code מתעלם ממשתני OTEL בהגדרות פרויקט). תוכן prompts נשאר כבוי. הפעל מחדש את Claude Code לאחר השינוי.</p>
          </>
        ) : planErr ? <div className="err">לא ניתן לקרוא את הגדרות Claude Code: {planErr}</div> : <p className="hint">{info?.preview ? "זמין באפליקציה בלבד" : "טוען..."}</p>}
      </Card>
      <Card title="עצירה כללית">
        <div className="row">
          <button className={`btn ${info?.kill_switch ? "primary" : "danger"}`} onClick={() => run(() => api.setKillSwitch(!info?.kill_switch), (n) => info?.kill_switch ? "מתג העצירה כובה" : `מתג העצירה הופעל; נעצרו ${n} פעילויות מנוהלות`)}>
            {info?.kill_switch ? "כבה מתג עצירה" : "הפעל מתג עצירה (Kill switch)"}
          </button>
          <span className="hint">חוסם הפעלות חדשות ושמירות תקציב, ועוצר פעילויות שבבעלות המערכת בלבד. לא נוגע ב־WSL, Docker או תהליכים אחרים.</span>
        </div>
      </Card>
      <Card title="פרטיות, שמירה וגיבוי">
        <div className="row">
          <button className="btn" onClick={() => run(() => api.backupNow(), (p) => `גיבוי נשמר: ${p}`)} disabled={info?.preview}>גבה עכשיו</button>
          <label className="row">מחק היסטוריה ישנה מ־<input style={{ width: 80 }} className="ltr" value={days} onChange={(e) => setDays(e.target.value)} /> ימים</label>
          <button className="btn danger" disabled={info?.preview || !/^\d+$/.test(days)} onClick={() => run(() => api.purge(Number(days)), (n) => `נמחקו ${n} רשומות`)}>מחק</button>
        </div>
        <p className="hint">הנתונים נשמרים מקומית בלבד ({info?.data_dir}). גיבוי אינו כולל מפתחות — הם במאגר האישורים של מערכת ההפעלה. סגירת החלון מסתירה אותו למגש; הניטור ממשיך עד "יציאה מלאה" בתפריט המגש.</p>
      </Card>
    </>
  );
}
