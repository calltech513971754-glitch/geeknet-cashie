import { useContext, useEffect, useState } from "react";
import { api, type AgLocal, type BrowserExtStatus, type ToolStatus } from "../api";
import { Card, More, useDialog } from "../components/common";
import { biz } from "../bizApi";
import { LangCtx, useT, type Key } from "../i18n";
import { BrandTab, GuardTab } from "./SettingsExtra";
import { SettingsLook, type LookPart } from "./SettingsLook";
import type { AppInfo } from "../types";
import { BackupRestore } from "../components/BackupRestore";

type Plan = Awaited<ReturnType<typeof api.claudeTelemetryPlan>>;
type CodexPlan = Awaited<ReturnType<typeof api.codexTelemetryPlan>>;

type SettingsTab = "connect" | "alerts" | "look" | "brand" | "general" | "local" | "data";
const tabs: SettingsTab[] = ["connect", "look", "alerts", "brand", "general", "local", "data"];

/** Real state of one tool: "נספר" only when data from it is actually stored. */
function ToolBadge({ s }: { s?: ToolStatus }) {
  if (!s) return null;
  const when = s.last_at ? new Date(s.last_at).toLocaleString("he-IL", { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) : "";
  if (s.state === "counted") return <span className="badge ok" data-testid={`tool-${s.tool}`} title={`${s.observations} דיווחים; אחרון: ${when}`}>נספר</span>;
  if (s.state === "waiting") return <span className="badge warn" data-testid={`tool-${s.tool}`} title="מחובר, אבל עוד לא הגיע ממנו נתון">מחכה לנתונים</span>;
  return <span className="badge muted" data-testid={`tool-${s.tool}`}>לא מחובר</span>;
}


/** Real state of the browser extension route, step by step: files, registration, profiles, contact. */
function ExtState({ ext }: { ext: BrowserExtStatus | null }) {
  if (!ext) return <div>Gemini, Grok, ChatGPT ו־Claude באתר: סופר הודעות (טוקנים: אין מקור).</div>;
  const when = (t?: string) => t ? new Date(t).toLocaleString("he-IL", { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) : "";
  const loaded = ext.profiles.filter((p) => p.loaded && !p.disabled);
  const missing = ext.profiles.filter((p) => !p.loaded && !/^(System Profile|Guest Profile)$/.test(p.profile));
  const name = (p: BrowserExtStatus["profiles"][number]) => `${p.browser} ${p.name ?? p.profile}`;
  const r = ext.host?.last_result;
  const resultText: Record<string, string> = { ok: "נספר", app_not_running: "האפליקציה לא רצה", app_token_unavailable: "אסימון האפליקציה לא זמין" };
  const step = (ok: boolean | null, text: string) => <li className={ok ? "ok" : ok === false ? "bad" : ""}>{ok ? "✓" : ok === false ? "✗" : "•"} {text}</li>;
  if (!ext.files_present) return <div>לא הותקן. לחץ "התקן", ואז טען את התיקייה בדפדפן.</div>;
  return (
    <ul className="ext-steps" data-testid="ext-steps">
      {step(ext.registered.length > 0 || ext.installed, ext.registered.length ? `רשום ל־${ext.registered.join(" ו־")}` : ext.installed ? "קבצים ורישום קיימים" : "לא רשום בדפדפן: לחץ התקן מחדש")}
      {step(loaded.length > 0 ? true : ext.profiles.length ? false : null, loaded.length ? `טעון ב: ${loaded.map(name).join(", ")}${missing.length ? ` · לא טעון ב: ${missing.map(name).join(", ")}` : ""}` : ext.profiles.length ? "לא טעון באף פרופיל דפדפן" : "לא נמצאו פרופילים של Chrome או Edge")}
      {step(ext.host?.last_contact_at ? (r == null || r === "ok") : false, ext.host?.last_contact_at ? `קשר אחרון מהדפדפן: ${when(ext.host.last_contact_at)}${r ? ` · ${resultText[r] ?? r}` : ""}${ext.host.last_host ? ` (${ext.host.last_host})` : ""}` : "הדפדפן עוד לא פנה לאפליקציה: טען את התוסף בפרופיל שבו אתה גולש ורענן (F5) את לשונית האתר")}
    </ul>
  );
}

export function Settings({ info, reload, look = null }: { info: AppInfo | null; reload: () => void; look?: { part: LookPart } | null }) {
  const t = useT();
  const lang = useContext(LangCtx);
  const [plan, setPlan] = useState<Plan | null>(null);
  const [codex, setCodex] = useState<CodexPlan | null>(null);
  const [gemini, setGemini] = useState<CodexPlan | null>(null);
  const [geminiErr, setGeminiErr] = useState<string | null>(null);
  const [ag, setAg] = useState<Awaited<ReturnType<typeof api.antigravityPlan>> | null>(null);
  const [agErr, setAgErr] = useState<string | null>(null);
  const [agLocal, setAgLocal] = useState<AgLocal | null>(null);
  const [agBusy, setAgBusy] = useState(false);
  const [grok, setGrok] = useState<Awaited<ReturnType<typeof api.grokTelemetryPlan>> | null>(null);
  const [tools, setTools] = useState<ToolStatus[]>([]);
  const status = (tool: ToolStatus["tool"]) => tools.find((x) => x.tool === tool);
  const [planErr, setPlanErr] = useState<string | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [tab, setTab] = useState<SettingsTab>(look ? "look" : "connect");
  useEffect(() => { if (look) setTab("look"); }, [look]);
  const [days, setDays] = useState("180");
  const [confirmPurge, setConfirmPurge] = useState(false);
  const purgeBox = useDialog(() => setConfirmPurge(false));
  const [names, setNames] = useState<boolean | null>(null);
  const [ext, setExt] = useState<BrowserExtStatus | null>(null);
  const extFolder = ext?.folder && ext.files_present ? ext.folder : null;
  const loadExt = () => api.browserExtensionStatus().then(setExt).catch(() => setExt(null));
  const [fromContent, setFromContent] = useState<boolean | null>(null);
  const [autostart, setAutostart] = useState<boolean | null>(null);
  const run = async (f: () => Promise<unknown>, ok: (r: unknown) => string) => {
    try { setMsg(ok(await f())); } catch (e) { setMsg("שגיאה: " + String(e)); }
    reload();
  };
  useEffect(() => {
    if (info && !info.preview) {
      api.claudeTelemetryPlan().then((p) => { setPlan(p); setPlanErr(null); }).catch((e) => setPlanErr(String(e)));
      api.codexTelemetryPlan().then(setCodex).catch((e) => setMsg(String(e)));
      api.grokTelemetryPlan().then(setGrok).catch(() => setGrok(null));
      api.geminiTelemetryPlan().then((g) => { setGemini(g); setGeminiErr(null); }).catch((e) => setGeminiErr(String(e)));
      api.antigravityLocalState().then(setAgLocal).catch(() => setAgLocal(null));
      api.antigravityPlan().then((g) => { setAg(g); setAgErr(null); }).catch((e) => setAgErr(String(e)));
    }
    api.toolStatus().then(setTools).catch(() => setTools([]));
    loadExt();
    api.getSessionNames().then(setNames).catch(() => setNames(null));
    biz.getTitlesFromContent().then(setFromContent).catch(() => setFromContent(null));
    if (info && !info.preview) api.autostartStatus().then(setAutostart).catch(() => setAutostart(null));
  }, [info]);

  return (
    <>
      <div className="page-head"><h2>{t("nav_settings")}</h2></div>
      <div className="card tabs settings-tabs" role="tablist" aria-label={t("set_parts")}>
        {tabs.map((k) => (
          <button key={k} role="tab" aria-selected={tab === k} className={`tab ${tab === k ? "active" : ""}`} onClick={() => { setTab(k); setMsg(null); setConfirmPurge(false); }}>{t(`set_${k}` as Key)}</button>
        ))}
      </div>
      {msg && <div className="banner demo" role="status">{msg}</div>}
      {tab === "general" && <Card title="הפעלה עם Windows">
        <label className="row" style={{ gap: 6 }}>
          <input type="checkbox" data-testid="autostart" checked={autostart === true} disabled={autostart == null || info?.preview}
            onChange={(e) => { const on = e.target.checked; api.setAutostart(on).then((v) => { setAutostart(v); setMsg(v ? "האפליקציה תיפתח מיד כשהמחשב עולה" : "האפליקציה לא תיפתח לבד כשהמחשב עולה"); }).catch((err) => setMsg("שגיאה: " + String(err))); }} />
          פתח את GeekNet_Cashier אוטומטית כשהמחשב עולה
        </label>
        <p className="hint">{autostart == null ? "מצב: לא ידוע (נבדק רק באפליקציה המותקנת)" : autostart ? "מצב: פעיל. נרשם ברשימת ההפעלה של המשתמש ב־Windows" : "מצב: כבוי"}. אפשר לראות ולכבות גם ב־Windows: הגדרות ← אפליקציות ← הפעלה.</p>
      </Card>}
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
      {tab === "connect" && <div className="settings-pair">
      <Card title="Claude Code — טלמטריה רשמית" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("claude_code")} /><More iconOnly title="Claude Code — טלמטריה רשמית">{plan && <p>קובץ ההגדרות: <span className="ltr">{plan.path}</span></p>}<p>נכתבים רק בלוק env, hook של SessionStart (לזיהוי תיקיית הפרויקט) ושורת סטטוס (statusLine) בקובץ ההגדרות של המשתמש (Claude Code מתעלם ממשתני OTEL בהגדרות פרויקט). שורת הסטטוס מריצה סקריפט קטן שנכתב ליד הקובץ ושולח ל־collector המקומי רק את אחוז הניצול של המנוי, מועד האיפוס, שם השיחה והמודל, ומציגה אותם בתחתית Claude Code. תוכן prompts נשאר כבוי.</p><p>הפעל מחדש את Claude Code לאחר השינוי.</p></More></div>}>
        {plan ? (
          <>
            {plan.conflicts.length > 0 ? (
              <div className="err">קיים יעד טלמטריה אחר ({plan.conflicts.map((c) => `${c.key}=${c.existing}`).join(", ")}). לא נחליף אותו בשקט.</div>
            ) : plan.changed_keys.length === 0 ? <div className="okmsg">כבר מוגדר</div> : <div>יתווספו: <span className="ltr">{plan.changed_keys.join(", ")}</span></div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={plan.conflicts.length > 0 || plan.changed_keys.length === 0 || !plan.token_persisted}
                title={plan.conflicts.length > 0 ? "קיים יעד טלמטריה אחר" : plan.changed_keys.length === 0 ? "כבר מוגדר, אין מה לשנות" : !plan.token_persisted ? "מאגר האישורים של Windows לא זמין, ולכן ההגדרה לא תשרוד הפעלה מחדש" : undefined} onClick={() => run(() => api.claudeTelemetryApply(false), (r) => `עודכן, הפעל מחדש את הכלי. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>{plan.changed_keys.length > 0 && plan.changed_keys.every((k) => k.startsWith("hooks.")) ? "הפעל זיהוי פרויקטים (עם גיבוי)" : "הגדר ניטור וזיהוי פרויקטים (עם גיבוי)"}</button>
              {plan.conflicts.length > 0 && <button className="btn danger" onClick={() => run(() => api.claudeTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים (עם גיבוי)</button>}
            </div>
            {plan.statusline_conflict && (
              <div className="row" style={{ marginTop: 8 }}>
                <div className="err" style={{ flex: 1 }}>יש לך כבר שורת סטטוס (statusLine) משלך ב־Claude Code. לא נחליף אותה בשקט, ולכן מכסת המנוי ושמות השיחות לא ייאספו.</div>
                <button className="btn danger" onClick={() => run(() => api.claudeTelemetryApply(true), () => "שורת הסטטוס הוחלפה בשל GeekNet_Cashier; הקובץ הקודם גובה")}>החלף בשורת הסטטוס שלנו (עם גיבוי)</button>
              </div>
            )}
          </>
        ) : planErr ? <div className="err">לא ניתן לקרוא את הגדרות Claude Code: {planErr}</div> : <p className="hint">{info?.preview ? "זמין באפליקציה בלבד" : "טוען..."}</p>}
      </Card>
      <Card title="אתרי AI בדפדפן" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("browser")} /><More iconOnly title="תוסף דפדפן">
        <p>באתרים של Gemini, Grok, ChatGPT ו־Claude (Chrome או Edge) אף ספק לא מדווח כמה טוקנים נוצלו. התוסף סופר כל הודעה שאתה שולח כבקשה אחת, עם שם המודל שמוצג באתר. הטוקנים נשארים "לא ידוע". התוסף לא קורא את תוכן השיחה, עוגיות או סיסמאות.</p>
        <p>Chrome לא מאפשר לאפליקציה להתקין תוסף לבד. אחרי "התקן": פתח <span className="ltr">chrome://extensions</span> (או <span className="ltr">edge://extensions</span>), הפעל "מצב מפתח", לחץ "טען פריט לא ארוז" ובחר את התיקייה שמוצגת כאן.</p>
        <p><strong>חשוב:</strong> התוסף נטען לכל פרופיל של Chrome בנפרד. אם יש לך כמה פרופילים, טען אותו בפרופיל שבו אתה גולש ב־Grok וב־Gemini. אחרי הטעינה רענן (F5) לשוניות של האתרים שכבר היו פתוחות.</p>
        <p>לא נספרים: Gemini שבתוך Chrome (חלונית הצד), אפליקציות שולחן העבודה והטלפון. נבדק בבדיקות אוטומטיות, עדיין לא מול האתרים עצמם.</p>
      </More></div>}>
        <ExtState ext={ext} />
        {extFolder && (
          <div className="row" style={{ gap: 8, flexWrap: "nowrap" }}>
            <code className="ltr" style={{ userSelect: "all", overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap", minWidth: 0 }} title={extFolder}>{extFolder}</code>
            <button className="btn" style={{ whiteSpace: "nowrap", flexShrink: 0 }} onClick={() => navigator.clipboard?.writeText(extFolder).then(() => setMsg("הנתיב הועתק. ב־chrome://extensions: מצב מפתח ← טען פריט לא ארוז ← הדבק"), () => {})}>העתק נתיב</button>
          </div>
        )}
        <div className="row" style={{ marginTop: 8 }}>
          <button className="btn primary" disabled={info?.preview} onClick={() => run(async () => { const r = await api.browserExtensionSetup(); await loadExt(); return r; }, (r) => { const x = r as { registered: string[] }; return `התוסף הוכן${x.registered.length ? ` ונרשם ל־${x.registered.join(" ו־")}` : ""}. עכשיו טען את התיקייה בדפדפן (פרטים ב־"מידע נוסף").`; })}>{ext?.installed ? "התקן מחדש" : "התקן"}</button>
          <button className="btn" onClick={() => loadExt()}>בדוק שוב</button>
        </div>
      </Card>
      </div>}
      {tab === "data" && <Card title="שמות שיחות">
        <label className="row" style={{ gap: 8 }}>
          <input type="checkbox" checked={names ?? true} disabled={names == null} onChange={(e) => run(async () => { await api.setSessionNames(e.target.checked); setNames(e.target.checked); }, () => e.target.checked ? "שמות שיחות יישמרו ויוצגו" : "שמות שיחות חדשים לא יישמרו")} />
          שמור והצג את שם השיחה (כפי ש־Claude Code קורא לה) ליד כל בקשה
        </label>
        <label className="row" style={{ gap: 8 }}>
          <input type="checkbox" checked={fromContent ?? true} disabled={fromContent == null} onChange={(e) => run(async () => { await biz.setTitlesFromContent(e.target.checked); setFromContent(e.target.checked); }, () => e.target.checked ? "שיחה בלי שם תקבל שם קצר מההודעה הראשונה" : "לא ייקבעו שמות מתוכן ההודעות")} />
          כשאין שם מהכלי: תן לשיחה שם קצר מההודעה הראשונה (עד 60 תווים, מנוקה ממפתחות, נשמר רק כאן)
        </label>
        <p className="hint">שם השיחה עלול לרמוז על התוכן שלה. הוא נשמר רק במחשב הזה, ונכלל ביצוא CSV. כיבוי עוצר שמירה של שמות חדשים; שמות שכבר נשמרו נמחקים יחד עם הנתונים במחיקה לפי תאריך.</p>
      </Card>}
      {tab === "connect" && <div className="settings-pair three">
      <Card title="Codex (GPT)" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("codex")} /><More iconOnly title="Codex (GPT)">{codex && <p>קובץ ההגדרות: <span className="ltr">{codex.path}</span></p>}<p>Codex (בטרמינל, ב־VS Code ובאפליקציה) שומר במחשב קובץ לכל שיחה, ובו מספר הטוקנים של כל בקשה, אחוז הניצול של המנוי ומועד האיפוס. האפליקציה קוראת משם רק את המספרים האלה, בלי תוכן השיחה, ולא משנה את הקבצים. לכן אין צורך בהגדרה: מספיק לעבוד ב־Codex.</p><p>הלחצן "הגדר" מוסיף גם טלמטריה רשמית (בלוק <span className="ltr">[otel]</span>) לדיווח מיידי. תוכן prompts נשאר כבוי. האתר והאפליקציה של ChatGPT לא מדווחים טוקנים.</p></More></div>}>
        {codex ? (
          <>
            {codex.conflict ? <div className="err">ב־Codex מוגדר יעד טלמטריה אחר (<span className="ltr">{codex.conflict}</span>). לא נחליף אותו בשקט.</div>
              : <div>{!codex.changed ? "נספר לבד. דיווח מיידי מוגדר." : "נספר לבד, בלי הגדרה. רשות: דיווח מיידי"}</div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={!!codex.conflict || !codex.changed || !codex.token_persisted} onClick={() => run(() => api.codexTelemetryApply(false), (r) => `עודכן, הפעל מחדש את הכלי. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>הגדר (עם גיבוי)</button>
              {codex.conflict && <button className="btn danger" onClick={() => run(() => api.codexTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים</button>}
            </div>
          </>
        ) : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>
      <Card title="Gemini · Antigravity (התוכנה עצמה)" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><More iconOnly title="קריאה מתוך Antigravity"><p>כשהמתג דלוק, האפליקציה מוצאת את השרת המקומי ש־Antigravity מריצה במחשב הזה וקוראת ממנו את אחוז המכסה ומועד האיפוס של כל קבוצת מודלים, כל 5 דקות. רק קריאה, רק בתוך המחשב (127.0.0.1), שום דבר לא נשלח החוצה ושום תהליך לא נעצר.</p><p><strong>שים לב:</strong> Google לא מתירה לתוכנות צד שלישי לגשת לממשק הזה. זה עלול להפסיק לעבוד בכל עדכון של Antigravity, ובתיאוריה החשבון עלול להיחסם. כך עובדים גם הכלים האחרים שמציגים את המכסה של Antigravity.</p></More></div>}>
        {agLocal ? (
          <>
            <label className="row" style={{ gap: 6 }}>
              <input type="checkbox" checked={!!agLocal.on} disabled={agBusy} onChange={(e) => { const on = e.target.checked; setAgBusy(true); api.setAntigravityLocal(on).then((r) => setAgLocal({ ...r, on })).catch((x) => setAgErr(String(x))).finally(() => setAgBusy(false)); }} />
              לקרוא את המכסה מתוך Antigravity שפתוחה במחשב (כבוי כברירת מחדל)
            </label>
            {agLocal.on && <p className="hint" style={{ marginTop: 6 }}>
              {agBusy ? "בודק…" : ({ ok: `נקרא${agLocal.at ? " ב־" + new Date(agLocal.at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" }) : ""}: ${agLocal.quotas ?? 0} מכסות`, no_quota: "Antigravity ענתה, אבל בלי נתוני מכסה", not_running: "Antigravity לא פתוחה במחשב הזה כרגע", no_answer: "Antigravity פתוחה אבל לא ענתה (ייתכן שגרסה חדשה שינתה את הממשק)", error: `שגיאה: ${agLocal.detail ?? ""}`, never: "עוד לא נבדק", off: "" } as Record<string, string>)[agLocal.state]}
              {" "}<button className="btn" disabled={agBusy} onClick={() => { setAgBusy(true); api.antigravityLocalRefresh().then((r) => setAgLocal({ ...r, on: true })).catch((x) => setAgErr(String(x))).finally(() => setAgBusy(false)); }}>בדוק עכשיו</button>
            </p>}
          </>
        ) : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>
      <Card title="Gemini · Antigravity CLI" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("antigravity_cli")} /><More iconOnly title="Gemini · Antigravity CLI">{ag && <p>קובץ ההגדרות: <span className="ltr">{ag.path}</span></p>}<p>מוסיף ל־Antigravity CLI את שורת הסטטוס שלנו (מתחת לשורה הרגילה שלו). דרכה Antigravity מוסר בעצמו את אחוז המכסה של כל קבוצת מודלים ומועד האיפוס, שם השיחה, המודל והטוקנים של השיחה. הנתונים מופיעים ב"מנויים ומכסות" אחרי ההודעה הבאה ב־CLI.</p><p>Google לא מאפשרת לתוכנות צד שלישי לפנות לשרתי Antigravity, ולכן אפליקציית Antigravity (IDE) והאתר של Gemini לא נמדדים: את המכסה שלהם רואים רק בתוך Antigravity. נבדק מול נתוני דוגמה בלבד, עוד לא מול Antigravity CLI אמיתי.</p></More></div>}>
        {ag ? (
          <>
            {ag.conflict ? <div className="err">ב־Antigravity CLI כבר מוגדרת שורת סטטוס אחרת (<span className="ltr">{ag.conflict}</span>). לא נחליף אותה בשקט.</div>
              : !ag.changed ? <div className="okmsg">כבר מוגדר</div> : <div>{ag.cli_folder ? "תתווסף שורת סטטוס שמדווחת לאפליקציה" : "Antigravity CLI לא נמצא במחשב הזה (אין תיקייה ~/.gemini/antigravity-cli). אפשר להגדיר מראש."}</div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={!!ag.conflict || !ag.changed || !ag.token_persisted} onClick={() => run(() => api.antigravityApply(false), (r) => `עודכן. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>הגדר (עם גיבוי)</button>
              {ag.conflict && <button className="btn danger" onClick={() => run(() => api.antigravityApply(true), () => "שורת הסטטוס הוחלפה; הקובץ הקודם גובה")}>החלף את הקיימת</button>}
            </div>
          </>
        ) : agErr ? <div className="err">{agErr}</div> : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>
      <Card title="Gemini CLI" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("gemini_cli")} /><More iconOnly title="Gemini CLI">{gemini && <p>קובץ ההגדרות: <span className="ltr">{gemini.path}</span></p>}<p>נכתב רק בלוק <span className="ltr">telemetry</span> בקובץ ההגדרות של Gemini CLI, שמפנה את הדיווח הרשמי שלו ל־collector המקומי. נספרים טוקנים לכל בקשה ולכל מודל. תוכן prompts נשאר כבוי, וכתובת הדוא"ל שלך לא נשמרת.</p><p>הפעל מחדש את Gemini CLI לאחר השינוי. האתר והאפליקציה של Gemini לא מדווחים טוקנים. שים לב: לפי Google, מאז 18.6.2026 Gemini CLI עובד רק עם מפתח API בתשלום או רישיון ארגוני; מנויי Pro/Ultra עברו ל־Antigravity (הכרטיס הקודם). עדיין לא נוסה מול Gemini CLI אמיתי.</p></More></div>}>
        {gemini ? (
          <>
            {gemini.conflict ? <div className="err">ב־Gemini CLI מוגדר יעד טלמטריה אחר (<span className="ltr">{gemini.conflict}</span>). לא נחליף אותו בשקט.</div>
              : !gemini.changed ? <div className="okmsg">כבר מוגדר</div> : <div>יתווסף דיווח ל־collector המקומי</div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={!!gemini.conflict || !gemini.changed || !gemini.token_persisted} onClick={() => run(() => api.geminiTelemetryApply(false), (r) => `עודכן, הפעל מחדש את הכלי. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>הגדר (עם גיבוי)</button>
              {gemini.conflict && <button className="btn danger" onClick={() => run(() => api.geminiTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים</button>}
            </div>
          </>
        ) : geminiErr ? <div className="err">{geminiErr}</div> : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>
      <Card title="Grok Build" extra={<div className="row" style={{ flexWrap: "nowrap", gap: 6 }}><ToolBadge s={status("grok_build")} /><More iconOnly title="Grok Build">
        <p><strong>התוכנה (Grok Build לשולחן העבודה):</strong> נספרת לבד, בלי הגדרה. התוכנה שומרת במחשב רשומה לכל הודעה, ו־GeekNet_Cashier קורא משם, לקריאה בלבד, רק את שעת ההודעה ושם המודל. תוכן השיחה ופרטי ההתחברות לא נקראים. כל הודעה ששלחת נספרת כבקשה אחת. התוכנה עצמה רושמת 0 במונה הטוקנים, ולכן הטוקנים מוצגים "לא ידוע" ולא 0. המבנה לא מתועד ונבדק על שיחה אחת בלבד.</p>
        <p><strong>Grok Build CLI (בטרמינל):</strong> הלחצן "הגדר" כותב את בלוק <span className="ltr">[telemetry]</span> בקובץ {grok ? <span className="ltr">{grok.path}</span> : <span className="ltr">~/.grok/config.toml</span>}, שמפנה את הדיווח הרשמי של הכלי ל־collector המקומי. כך נספרים טוקנים לכל בקשה ולכל מודל. תוכן prompts, תשובות וכלים נשאר כבוי. נבדק בבדיקות אוטומטיות, עדיין לא מול הכלי עצמו.</p>
        <p>מכסת מנוי של Grok: לספק אין מקור רשמי לקריאה, ולכן היא לא מוצגת.</p>
      </More></div>}>
        {grok ? (
          <>
            <div>{grok.desktop_present ? "התוכנה: נספרת לבד (טוקנים, מודל ושם שיחה מהלוג של התוכנה)." : "התוכנה לא נמצאה במחשב הזה."}</div>
            {grok.conflict ? <div className="err">ב־Grok Build CLI מוגדר יעד טלמטריה אחר (<span className="ltr">{grok.conflict}</span>). לא נחליף אותו בשקט.</div>
              : <div className="hint" style={{ margin: 0 }}>CLI: {!grok.changed ? "דיווח טוקנים מוגדר" : grok.cli_present ? "אפשר להוסיף דיווח טוקנים" : "לא נמצא במחשב הזה"}</div>}
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" disabled={!!grok.conflict || !grok.changed || !grok.token_persisted || !grok.cli_present} onClick={() => run(() => api.grokTelemetryApply(false), (r) => `עודכן, הפעל מחדש את הכלי. גיבוי: ${(r as { backup: string | null }).backup ?? "לא היה קובץ קודם"}`)}>הגדר CLI (עם גיבוי)</button>
              {grok.conflict && <button className="btn danger" onClick={() => run(() => api.grokTelemetryApply(true), () => "היעד הוחלף; הקובץ הקודם גובה")}>החלף יעד קיים</button>}
            </div>
          </>
        ) : <p className="hint">זמין באפליקציה בלבד</p>}
      </Card>
      </div>}

      {tab === "alerts" && <GuardTab say={setMsg} />}
      {tab === "look" && <SettingsLook open={look} say={setMsg} />}
      {tab !== "look" && lang !== "he" && <p className="hint">{t("he_only")}</p>}
      {tab === "brand" && <BrandTab say={setMsg} preview={!!info?.preview} />}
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
          <button className="btn" onClick={() => run(() => api.backupNow(), (p) => `גיבוי נשמר: ${p}`)} disabled={info?.preview}>גיבוי עכשיו</button>
          <label className="row">מחיקת היסטוריה מלפני יותר מ־<input style={{ width: 80 }} className="ltr" value={days} onChange={(e) => { setDays(e.target.value); setConfirmPurge(false); }} /> ימים</label>
          <button className="btn danger" disabled={info?.preview || !/^\d+$/.test(days)} onClick={() => setConfirmPurge(true)}>מחיקה…</button>
        </div>
        {confirmPurge && (
          <div className="drawer-bg" onClick={() => setConfirmPurge(false)}>
            <div ref={purgeBox} className="card drawer small-window" role="alertdialog" aria-modal="true" aria-label="אישור מחיקת היסטוריה" onClick={(e) => e.stopPropagation()}>
              <h3>למחוק לצמיתות את כל הרשומות מלפני יותר מ־{days} ימים?</h3>
              <p>אי אפשר להחזיר רשומות שנמחקו. אפשר לשמור קודם גיבוי, בלחיצה על "גיבוי עכשיו".</p>
              <div className="row">
                <button className="btn danger solid" onClick={() => { setConfirmPurge(false); void run(() => api.purge(Number(days)), (n) => `רשומות שנמחקו: ${n}`); }}>מחיקה לצמיתות</button>
                <button className="btn" onClick={() => setConfirmPurge(false)}>ביטול</button>
              </div>
            </div>
          </div>
        )}
        <p className="hint">הנתונים נשמרים מקומית בלבד ({info?.data_dir}). הגיבוי לא כולל מפתחות: הם נשמרים במאגר האישורים של מערכת ההפעלה. סגירת החלון מסתירה אותו למגש; הניטור ממשיך עד "יציאה מלאה" בתפריט המגש.</p>
      </Card>}
      {tab === "data" && <BackupRestore refresh={msg} />}
    </>
  );
}
