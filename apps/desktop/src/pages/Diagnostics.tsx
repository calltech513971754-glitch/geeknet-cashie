// Connection check per provider. Every line is a real local check; nothing here calls a provider or costs money.
import { useEffect, useState } from "react";
import { call } from "../api";
import { Card, More, ProviderGlyph } from "../components/common";

type Act = { total: number; day: number; last_at: string | null } | null;
type Web = { extension_installed: boolean; pages: Act; messages: Act };
export type Diag = {
  collector_running: boolean;
  anthropic: { web: Web; otel: Act };
  openai: { web: Web; codex_files: Act; otel: Act };
  google: { web: Web; cli_configured: boolean; otel: Act };
  xai: { web: Web; desktop_present: boolean; desktop: Act; desktop_log?: Act; cli_configured: boolean; otel: Act };
};

const when = (a: Act) => (a?.last_at ? new Date(a.last_at).toLocaleString("he-IL", { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) : "");
type Step = { ok: boolean | null; text: string; fix?: string };
function Steps({ steps }: { steps: Step[] }) {
  return (
    <ul style={{ margin: 0, paddingInlineStart: 18, fontSize: 13, lineHeight: 1.55 }}>
      {steps.map((s, i) => (
        <li key={i} title={s.ok === false ? s.fix : undefined}><span className={`badge nodot ${s.ok === true ? "ok" : s.ok === false ? "bad" : "muted"}`} style={{ fontSize: 11, padding: "0 6px" }}>{s.ok === true ? "תקין" : s.ok === false ? "חסר" : "מידע"}</span> {s.text}{s.ok === false && s.fix ? <span className="hint"> — {s.fix}</span> : null}</li>
      ))}
    </ul>
  );
}

function webSteps(site: string, w: Web): Step[] {
  return [
    { ok: w.extension_installed, text: "תוסף הדפדפן הותקן מהאפליקציה", fix: "הגדרות ← חיבור כלים ← אתרי AI בדפדפן ← התקן, ואז Load unpacked ב־chrome://extensions" },
    { ok: w.pages ? true : w.extension_installed ? false : null, text: w.pages ? `התוסף ראה את ${site} (אחרון: ${when(w.pages)})` : `התוסף עוד לא ראה את ${site}`, fix: "התוסף נטען לכל פרופיל של Chrome בנפרד: טען אותו בפרופיל שבו אתה גולש, ורענן את הלשונית" },
    { ok: w.messages ? true : w.pages ? false : null, text: w.messages ? `נספרו ${w.messages.total} הודעות (${w.messages.day} ב־24 השעות האחרונות)` : "עוד לא נספרה הודעה ששלחת באתר", fix: "שלח הודעה אחת באתר ובדוק שוב. אם האתר נראה אבל הודעות לא נספרות, ייתכן שהאתר שינה מבנה: דווח לנו" },
  ];
}

export function Diagnostics() {
  const [d, setD] = useState<Diag | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const load = () => call<Diag>("provider_diagnostics").then((x) => { setD(x); setErr(null); }).catch((e) => setErr(String(e)));
  useEffect(() => { load(); }, []);
  if (err) return <Card title="בדיקת חיבורים"><p className="hint">{err.includes("שולחן העבודה") ? "הבדיקה זמינה באפליקציה בלבד." : err}</p></Card>;
  if (!d) return <Card title="בדיקת חיבורים"><p className="hint">בודק…</p></Card>;
  return (
    <div className="page">
      <div className="row space"><span className="hint" style={{ margin: 0 }}>{d.collector_running ? "השירות המקומי פועל." : "השירות המקומי לא פועל: שום נתון לא ייקלט עד שיופעל (הגדרות ← שרתים מקומיים)."}</span><button className="btn" onClick={load}>בדוק שוב</button></div>
      <div className="diag-grid grow">
        <Card title={<><ProviderGlyph p="xai" size={18} /> Grok</>} extra={<More iconOnly title="Grok: מה אפשר למדוד"><p><strong>grok.com באתר (גם בחינם):</strong> התוסף סופר כל הודעה ששלחת ואת המודל שמוצג. Grok לא מציג טוקנים באתר, ולכן הם "לא ידוע".</p><p><strong>Grok Build (תוכנה):</strong> נקרא מהקבצים המקומיים שלה, לקריאה בלבד.</p><p><strong>Grok Build CLI:</strong> דיווח רשמי (OpenTelemetry) עם טוקנים.</p><p><strong>Grok Bot:</strong> סוכנים שרצים במחשב ענן של xAI, ולא כלולים בתוכנית Free או Plus. השימוש שלהם מוצג רק בהגדרות של Grok Bot וב־grok.com/dashboard, ואין מקור רשמי לקריאה מבחוץ. לכן אין ספירה ואין שליטה (ON/OFF) על Grok Bot.</p><p>מכסת מנוי של Grok: אין מקור רשמי לקריאה, ולכן לא מוצגת.</p></More>}>
          <Steps steps={[
            ...webSteps("grok.com", d.xai.web),
            { ok: d.xai.desktop_present ? (d.xai.desktop_log || d.xai.desktop ? true : false) : null, text: d.xai.desktop_present ? (d.xai.desktop_log ? `תוכנת Grok Build: נספרו ${d.xai.desktop_log.total} קריאות עם טוקנים` : d.xai.desktop ? `תוכנת Grok Build: נספרו ${d.xai.desktop.total} הודעות (בלי טוקנים)` : "תוכנת Grok Build נמצאה, אבל עוד לא נספרה הודעה") : "תוכנת Grok Build לא נמצאה במחשב", fix: "שלח הודעה בתוכנה; הספירה נבדקת כל חצי דקה" },
            { ok: d.xai.otel ? true : d.xai.cli_configured ? false : null, text: d.xai.otel ? `Grok Build CLI: ${d.xai.otel.total} דיווחים` : d.xai.cli_configured ? "Grok Build CLI מוגדר, עוד לא דיווח" : "Grok Build CLI לא מוגדר (רשות)" },
            { ok: null, text: "Grok Bot: לא נתמך (רץ בענן, אין מקור רשמי לשימוש)" },
          ]} />
        </Card>
        <Card title={<><ProviderGlyph p="google" size={18} /> Gemini</>} extra={<More iconOnly title="Gemini: מה אפשר למדוד"><p><strong>gemini.google.com (גם בחינם):</strong> התוסף סופר הודעות ששלחת. טוקנים: אין מקור באתר.</p><p>לא נספרים: חלונית Gemini בצד של Chrome, האפליקציה בטלפון, ו־Gemini בתוך Gmail/Docs.</p><p><strong>Gemini CLI:</strong> דיווח רשמי עם טוקנים. לפי Google, מאז יוני 2026 הוא עובד רק עם מפתח API בתשלום או רישיון ארגוני.</p></More>}>
          <Steps steps={[
            ...webSteps("gemini.google.com", d.google.web),
            { ok: d.google.otel ? true : d.google.cli_configured ? false : null, text: d.google.otel ? `Gemini CLI: ${d.google.otel.total} דיווחים` : d.google.cli_configured ? "Gemini CLI מוגדר, עוד לא דיווח" : "Gemini CLI לא מוגדר (דורש מפתח בתשלום)" },
          ]} />
        </Card>
        <Card title={<><ProviderGlyph p="anthropic" size={18} /> Claude</>}>
          <Steps steps={[...webSteps("claude.ai", d.anthropic.web), { ok: d.anthropic.otel ? true : null, text: d.anthropic.otel ? `Claude Code: ${d.anthropic.otel.total} דיווחים` : "Claude Code: עוד לא דיווח" }]} />
        </Card>
        <Card title={<><ProviderGlyph p="openai" size={18} /> ChatGPT / Codex</>}>
          <Steps steps={[...webSteps("chatgpt.com", d.openai.web), { ok: d.openai.codex_files || d.openai.otel ? true : null, text: d.openai.codex_files ? `Codex: ${d.openai.codex_files.total} בקשות מקבצי השיחות` : "Codex: עוד לא נמצאה פעילות" }]} />
        </Card>
      </div>
    </div>
  );
}
