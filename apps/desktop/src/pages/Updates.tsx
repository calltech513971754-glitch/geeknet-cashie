import { useState } from "react";
import { api } from "../api";
import { Card } from "../components/common";
import type { AppInfo } from "../types";
import { BugReportCard } from "../components/BugReport";
import { autoUpdateOn, setAutoUpdate } from "../components/AutoUpdater";

export function Updates({ info }: { info: AppInfo | null }) {
  const [msg, setMsg] = useState<string | null>(null);
  const [avail, setAvail] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [auto, setAuto] = useState(autoUpdateOn);
  const configured = info?.updater_configured ?? false;
  const check = async () => {
    setBusy(true); setMsg(null);
    try {
      const r = await api.checkUpdate();
      if (!r.configured) setMsg("עדכון אוטומטי לא מוגדר בגרסה זו");
      else if (r.available) { setAvail(r.version ?? null); setMsg(`גרסה ${r.version} זמינה.${r.notes ? " " + r.notes : ""}`); }
      else setMsg("הגרסה המותקנת היא העדכנית");
    } catch (e) { setMsg(String(e)); }
    setBusy(false);
  };
  const install = async () => {
    setBusy(true);
    try { setMsg(await api.installUpdate()); setAvail(null); } catch (e) { setMsg(String(e)); }
    setBusy(false);
  };
  return (
    <>
      <div className="page-head"><h2>GitHub ועדכונים</h2></div>
      <Card title="גרסה">
        <dl className="kv">
          <dt>גרסה מותקנת</dt><dd className="ltr">{info?.version ?? "—"}</dd>
          <dt>מערכת</dt><dd className="ltr">{info ? `${info.os} / ${info.arch}` : "—"}</dd>
          <dt>גרסת סכמת נתונים</dt><dd className="ltr">{info?.schema_version ?? "—"}</dd>
          <dt>מאגר קוד</dt><dd className="ltr">github.com/calltech513971754-glitch/geeknet-cashie</dd>
        </dl>
      </Card>
      <Card title="עדכון אוטומטי">
        <div className="row">
          <button className="btn" disabled={!configured || busy} title={!configured ? "גרסה זו נבנתה בלי מפתח חתימה לעדכונים" : undefined} onClick={check}>בדוק עדכונים</button>
          {avail && <button className="btn primary" disabled={busy} onClick={install}>התקן גרסה {avail}</button>}
          {configured ? <span className="badge ok">מוגדר (עדכונים חתומים בלבד)</span> : <span className="badge bad">לא מוגדר</span>}
        </div>
        <label className="row" style={{ gap: 8, marginTop: 8 }}>
          <input type="checkbox" checked={auto} onChange={(e) => { setAutoUpdate(e.target.checked); setAuto(e.target.checked); }} /> התקן עדכונים אוטומטית (בהפעלה וכל חצי שעה, רק כשאין סוכן מנוהל פעיל)
        </label>
        {msg && <div className="hint" role="status" style={{ fontWeight: 600 }}>{msg}</div>}
        <p className="hint">
          {configured
            ? "כל דחיפה לענף הראשי ב־GitHub בונה ומפרסמת גרסה חתומה, והאפליקציה מתקינה אותה לבד. החתימה נבדקת לפני התקנה, ועדכון לא יותקן בזמן שיש ריצות מנוהלות פעילות. ההתקנה נעשית מעל הגרסה הקיימת: החשבונות, המפתחות, ההגדרות וההיסטוריה נשמרים, ולפני שדרוג מסד הנתונים נשמר גיבוי."
            : "גרסה זו נבנתה בלי מפתח חתימה לעדכונים, לכן אין עדכון אוטומטי. כדי להפעיל: בעל המאגר יוצר מפתח חתימה ומוסיף אותו ל־GitHub Secrets (ראה docs/RELEASE_AND_UPDATE.md). עד אז מורידים גרסה חדשה מ־GitHub Actions."}
          {" "}ה־installer אינו חתום ב־Authenticode עד שיתווסף תעודת חתימת קוד, ולכן Windows SmartScreen עשוי להזהיר.
        </p>
      </Card>
      <BugReportCard />
    </>
  );
}
