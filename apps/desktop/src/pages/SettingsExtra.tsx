// Settings tabs added in 0.2: appearance, loop guard (backend rules), report branding and exchange rates.
import { useEffect, useState } from "react";
import { applyAppearance, defaultAppearance, fonts, loadAppearance, saveAppearance, type Appearance } from "../appearance";
import { biz, type Branding, type ClaudeAppProbe, type GuardConfig } from "../bizApi";
import { Card, More } from "../components/common";
import { fableSirenOn, setFableSiren, testFableAlarm } from "../components/FableAlarm";
import { defaultLoopSettings, loadLoopSettings, playSiren, saveLoopSettings, type LoopSettings } from "../components/LoopGuard";

const err = (e: unknown) => "שגיאה: " + String(e).replace(/^Error:\s*/, "");

export function AppearanceTab({ say }: { say: (m: string) => void }) {
  const [saved, setSaved] = useState<Appearance>(loadAppearance);
  const [a, setA] = useState<Appearance>(saved);
  const set = (p: Partial<Appearance>) => { const n = { ...a, ...p }; setA(n); applyAppearance(n); };
  useEffect(() => () => applyAppearance(loadAppearance()), []); // leaving without saving restores the saved look
  const dirty = JSON.stringify(a) !== JSON.stringify(saved);
  return (
    <div className="settings-pair">
      <Card title="מראה וטקסט">
        <div className="form">
          <label>גופן<select value={a.font} onChange={(e) => set({ font: e.target.value })}>{fonts.map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select></label>
          <label>גודל טקסט ({a.size}px)<input type="range" min={13} max={20} value={a.size} onChange={(e) => set({ size: Number(e.target.value) })} aria-valuetext={`${a.size} פיקסלים`} /></label>
          <label>צפיפות<select value={a.density} onChange={(e) => set({ density: e.target.value as Appearance["density"] })}><option value="compact">דחוס</option><option value="normal">רגיל</option><option value="comfortable">מרווח</option></select></label>
          <label>ערכת צבעים<select value={a.theme} onChange={(e) => set({ theme: e.target.value as Appearance["theme"] })}><option value="light">בהיר</option><option value="dark">כהה</option><option value="contrast">ניגודיות גבוהה</option></select></label>
        </div>
        <div className="row" style={{ marginTop: 10 }}>
          <button className="btn primary" disabled={!dirty} onClick={() => { saveAppearance(a); setSaved(a); say("המראה נשמר"); }}>שמור</button>
          <button className="btn" disabled={!dirty} onClick={() => { setA(saved); applyAppearance(saved); }}>בטל שינויים</button>
          <button className="btn" onClick={() => { setA(defaultAppearance); applyAppearance(defaultAppearance); }}>ברירת מחדל</button>
        </div>
        <p className="hint">השינוי מוצג מייד כתצוגה מקדימה, ונשמר רק בלחיצה על "שמור". נשמר במחשב הזה.</p>
      </Card>
      <Card title="תצוגה מקדימה">
        <div className="font-preview">
          <p style={{ margin: "0 0 6px" }}>קופת המנויים: Claude Pro · 34% נוצל · מתאפס בעוד 2:05</p>
          <p style={{ margin: "0 0 6px" }}>חשבון: <bdi className="ltr">name@example.com</bdi> · נתיב: <bdi className="ltr">C:\Users\USER\Documents\GeekNet</bdi></p>
          <p style={{ margin: 0 }}>סכום: <bdi className="ltr">$12.40</bdi> = <bdi className="ltr">₪45.88</bdi> · 1,234,567 טוקנים · <span className="badge ok">פעיל</span> <span className="badge warn">חלקי</span> <span className="badge bad">נכשל</span></p>
        </div>
      </Card>
    </div>
  );
}

export function GuardTab({ say }: { say: (m: string) => void }) {
  const [cfg, setCfg] = useState<GuardConfig | null>(null);
  const [loop, setLoop] = useState<LoopSettings>(loadLoopSettings);
  useEffect(() => { biz.getGuardConfig().then(setCfg).catch((e) => say(err(e))); }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const setL = (p: Partial<LoopSettings>) => { const n = { ...loop, ...p }; setLoop(n); saveLoopSettings(n); };
  const [fable, setFable] = useState(fableSirenOn);
  const num = (v: string, lo: number, hi: number) => Math.min(hi, Math.max(lo, /^\d+$/.test(v) ? Number(v) : lo));
  if (!cfg) return <Card title="התראת לולאה"><p className="hint">טוען…</p></Card>;
  const set = (p: Partial<GuardConfig>) => setCfg({ ...cfg, ...p });
  return (
    <div className="settings-pair">
      <Card title="כללי התראת לולאה" extra={<More iconOnly title="איך זה עובד"><p>סוכן שהופעל מהאפליקציה נבדק כל 2 שניות: אותה בקשה 4 פעמים או יותר ב־5 דקות, 5 שגיאות או ניסיונות חוזרים, או מעבר של סף הטוקנים. כשמתגלה בעיה נשמרת התראה עם מועד יעד. הבדיקה, הספירה והעצירה רצות ברקע גם כשהחלון סגור למגש.</p><p>במצב "עצירה" ההחלטה נקבעת פעם אחת בלבד: אם לחצת "שימשיך" לפני הסוף הסוכן ממשיך; אם הזמן נגמר הוא נעצר ותוצאת העצירה נרשמת. שעות שקט משתיקות רק את הסירנה, לא את העצירה.</p></More>}>
        <div className="form">
          <label>מצב<select value={cfg.mode} onChange={(e) => set({ mode: e.target.value as GuardConfig["mode"] })}><option value="enforce">עצירה אוטומטית בסוף הספירה</option><option value="monitor">ניטור בלבד (התראה בלי עצירה)</option></select></label>
          <label>זמן תגובה (שניות)<input className="ltr" value={cfg.response_secs} onChange={(e) => set({ response_secs: num(e.target.value, 10, 600) })} /></label>
          <label>המתנה לעצירה (שניות)<input className="ltr" value={cfg.stop_timeout_secs} onChange={(e) => set({ stop_timeout_secs: num(e.target.value, 1, 60) })} /></label>
          <label>סף טוקנים ב־5 דקות<input className="ltr" value={cfg.burn_tokens} onChange={(e) => set({ burn_tokens: num(e.target.value, 0, 1_000_000_000) })} /></label>
          <label>אחרי "שימשיך" (דקות)<input className="ltr" value={cfg.continue_minutes} onChange={(e) => set({ continue_minutes: num(e.target.value, 1, 1440) })} /></label>
          <label>שעות שקט מ־<input type="time" value={cfg.quiet_from ?? ""} onChange={(e) => set({ quiet_from: e.target.value || null })} /></label>
          <label>עד<input type="time" value={cfg.quiet_to ?? ""} onChange={(e) => set({ quiet_to: e.target.value || null })} /></label>
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" checked={cfg.sound} onChange={(e) => set({ sound: e.target.checked })} /> סירנה</label>
        </div>
        <div className="row" style={{ marginTop: 8 }}>
          <button className="btn primary" onClick={() => biz.setGuardConfig("default", cfg).then(() => say("הכללים נשמרו")).catch((e) => say(err(e)))}>שמור</button>
          <button className="btn" onClick={() => biz.setGuardConfig("default", null).then(() => biz.getGuardConfig()).then((c) => { setCfg(c); say("חזר לברירת מחדל (60 שניות, עצירה)"); }).catch((e) => say(err(e)))}>ברירת מחדל</button>
        </div>
      </Card>
      <Card title="צליל במחשב הזה">
        <div className="form">
          <label>אורך הסירנה (שניות)<input className="ltr" style={{ width: 90 }} value={loop.sirenSecs} onChange={(e) => setL({ sirenSecs: Math.min(60, /^\d+$/.test(e.target.value) ? Number(e.target.value) : 0) })} /></label>
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" checked={loop.dnd} onChange={(e) => setL({ dnd: e.target.checked })} /> נא לא להפריע: בלי סירנה (החלון והספירה נשארים)</label>
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" data-testid="fable-siren-toggle" checked={fable} onChange={(e) => { setFableSiren(e.target.checked); setFable(e.target.checked); }} /> תזכורת עדינה (צליל קצר והדגשה) בחלון הטיימר כששיחת Fable מתחילה, וחוזרת כל 5 דקות כל עוד היא פעילה</label>
        </div>
        <div className="row" style={{ marginTop: 8 }}>
          <button className="btn" onClick={() => playSiren(loop.sirenSecs)} disabled={loop.sirenSecs === 0}>השמע לבדיקה</button>
          <button className="btn" data-testid="fable-test" disabled={!fable} onClick={() => testFableAlarm().then(() => say("חלון הטיימר אמור לקפוץ עכשיו עם התראת Fable לבדיקה")).catch((e) => say(err(e)))}>בדוק התראת Fable</button>
          <button className="btn" data-testid="claude-app-probe" onClick={() => biz.claudeAppProbe().then((p) => say(probeText(p))).catch((e) => say(err(e)))}>בדוק זיהוי באפליקציית Claude</button>
          <button className="btn" onClick={() => { setLoop(defaultLoopSettings); saveLoopSettings(defaultLoopSettings); }}>ברירת מחדל</button>
        </div>
        <p className="hint">צ'אט באפליקציית Claude לא משאיר רישום מקומי. שם התזכורת נשענת רק על שם המודל שמוצג בחלון האפליקציה (נקרא דרך ממשק הנגישות של Windows, רק שמות כפתורים, בלי תוכן השיחה), ורק כשהחלון מלפנים ועובדים במחשב. אין טוקנים ואין שם שיחה.</p>
        <p className="hint">חל על סוכנים שהופעלו מתוך האפליקציה (רק אותם אפשר לעצור בבטחה). פעילות בכלים אחרים מנוטרת בלבד.</p>
      </Card>
    </div>
  );
}

/** What the Claude-app check saw, in plain words (numbers as Windows reported them, nothing guessed). */
export function probeText(p: ClaudeAppProbe): string {
  if (!p.supported) return "הזיהוי באפליקציית Claude זמין רק ב-Windows";
  if (p.windows === 0) return "לא נמצא חלון פתוח של אפליקציית Claude";
  const base = `חלונות Claude: ${p.windows} · כפתורים שנקראו: ${p.controls} · החלון ${p.in_front ? "מלפנים" : "לא מלפנים"}`;
  if (p.label) return `זוהה ${p.label} באפליקציית Claude. ${base}`;
  if (p.controls === 0) return `Windows לא החזיר כפתורים מחלון Claude, ולכן אי אפשר לזהות שם מודל. ${base}${p.error ? ` · ${p.error}` : ""}`;
  return `לא נמצא Fable בבורר המודל של אפליקציית Claude. ${base}`;
}

export function BrandTab({ say, preview }: { say: (m: string) => void; preview: boolean }) {
  const [b, setB] = useState<Branding | null>(null);
  const [logo, setLogo] = useState<string | null>(null);
  const [fx, setFx] = useState<Awaited<ReturnType<typeof biz.fxStatus>> | null>(null);
  const [manual, setManual] = useState({ date: new Date().toISOString().slice(0, 10), rate: "", note: "" });
  const [tz, setTz] = useState("Asia/Jerusalem");
  const loadFx = () => biz.fxStatus().then(setFx).catch(() => setFx(null));
  useEffect(() => {
    biz.getBranding().then((r) => { setB(r.branding); setLogo(r.logo); }).catch((e) => say(err(e)));
    biz.getReportTz().then(setTz).catch(() => {});
    loadFx();
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const upload = (f: File | undefined) => {
    if (!f) return;
    if (f.size > 512 * 1024) { say("הלוגו גדול מ־512KB"); return; }
    const r = new FileReader();
    r.onload = () => biz.setBrandLogo(String(r.result)).then(() => { setLogo(String(r.result)); say("הלוגו נשמר"); }).catch((e) => say(err(e)));
    r.readAsDataURL(f);
  };
  return (
    <div className="settings-pair">
      <Card title="מיתוג הדוחות" extra={<More iconOnly title="מיתוג"><p>פרטי העסק המנפיק מופיעים בראש כל דוח ללקוח. לוגו: PNG או JPEG עד 512KB. הקובץ נבדק (סוג ותוכן) ונשמר במסד הנתונים המקומי.</p><p>הדוח אינו חשבונית מס ומסומן כך.</p></More>}>
        {b ? (
          <>
            <div className="form">
              <label>שם העסק<input value={b.business_name} onChange={(e) => setB({ ...b, business_name: e.target.value })} /></label>
              <label>מספר עוסק / ח.פ.<input className="ltr" value={b.business_id ?? ""} onChange={(e) => setB({ ...b, business_id: e.target.value || null })} /></label>
              <label>פרטי קשר<input value={b.contact ?? ""} onChange={(e) => setB({ ...b, contact: e.target.value || null })} /></label>
              <label>כתובת<input value={b.address ?? ""} onChange={(e) => setB({ ...b, address: e.target.value || null })} /></label>
              <label>צבע<input type="color" value={b.color} onChange={(e) => setB({ ...b, color: e.target.value })} /></label>
              <label>שורת תחתית<input value={b.footer ?? ""} onChange={(e) => setB({ ...b, footer: e.target.value || null })} /></label>
            </div>
            <div className="row" style={{ marginTop: 8 }}>
              <button className="btn primary" onClick={() => biz.setBranding(b).then(() => say("פרטי המיתוג נשמרו")).catch((e) => say(err(e)))}>שמור</button>
              {logo && <img src={logo} alt="לוגו העסק" style={{ height: 32, maxWidth: 120, objectFit: "contain" }} />}
              <label className="btn">העלה לוגו<input type="file" accept="image/png,image/jpeg" hidden onChange={(e) => upload(e.target.files?.[0])} /></label>
              {logo && <button className="btn" onClick={() => biz.setBrandLogo(null).then(() => { setLogo(null); say("הלוגו הוסר; ישמש לוגו GeekNet"); }).catch((e) => say(err(e)))}>הסר לוגו</button>}
            </div>
          </>
        ) : <p className="hint">טוען…</p>}
      </Card>
      <Card title="שער דולר ואזור זמן" extra={<More iconOnly title="שער דולר"><p>השער היציג של בנק ישראל נמשך אוטומטית כל 6 שעות מהאתר הרשמי של בנק ישראל. כל יום מומר בשער של אותו יום, ואם לא פורסם (סוף שבוע, חג) בשער האחרון שפורסם לפניו, עם סימון. אפשר לקבוע שער ידני עם הערה; הוא לא דורס שער רשמי ולא משנה דוחות שכבר הופקו.</p><p>סכומים מחושבים בדיוק עשרוני ומעוגלים לאגורה רק בתצוגה.</p></More>}>
        {fx ? (
          <>
            <div>שער אחרון: {fx.latest ? <><bdi className="ltr">{fx.latest.rate}</bdi> ₪ לדולר · <bdi className="ltr">{fx.latest.rate_date}</bdi> · {fx.latest.source === "boi" ? "בנק ישראל" : `ידני (${fx.latest.note ?? ""})`}</> : <span className="muted">אין שער עדיין</span>}</div>
            <div className="hint" style={{ margin: 0 }}>משיכה אחרונה: {fx.last_fetch ? new Date(fx.last_fetch).toLocaleString("he-IL") : "עוד לא"}{fx.last_error ? ` · שגיאה: ${fx.last_error}` : ""}</div>
            <div className="mini-form" style={{ marginTop: 6 }}>
              <button className="btn" disabled={preview} onClick={() => biz.fxRefresh().then((n) => { say(`נקלטו ${n} שערים מבנק ישראל`); loadFx(); }).catch((e) => { say(err(e)); loadFx(); })}>משוך עכשיו</button>
              <input type="date" aria-label="תאריך שער ידני" value={manual.date} onChange={(e) => setManual({ ...manual, date: e.target.value })} />
              <input aria-label="שער ידני" className="ltr" placeholder="3.6500" style={{ width: 80 }} value={manual.rate} onChange={(e) => setManual({ ...manual, rate: e.target.value })} />
              <input aria-label="הערה לשער" placeholder="סיבה (חובה)" value={manual.note} onChange={(e) => setManual({ ...manual, note: e.target.value })} />
              <button className="btn" disabled={!manual.rate || !manual.note.trim()} onClick={() => biz.fxSetManual(manual.date, manual.rate.trim(), manual.note.trim()).then(() => { say("השער הידני נשמר"); loadFx(); }).catch((e) => say(err(e)))}>קבע ידנית</button>
            </div>
          </>
        ) : <p className="hint">טוען…</p>}
        <div className="mini-form" style={{ marginTop: 8 }}>
          <label className="row" style={{ gap: 6 }}>אזור זמן לדוחות ולגרפים
            <select value={tz} onChange={(e) => { const v = e.target.value; biz.setReportTz(v).then(() => { setTz(v); say("אזור הזמן נשמר"); }).catch((x) => say(err(x))); }}>
              {["Asia/Jerusalem", "UTC", "Europe/London", "America/New_York"].map((z) => <option key={z} value={z}>{z}</option>)}
            </select>
          </label>
        </div>
      </Card>
    </div>
  );
}
