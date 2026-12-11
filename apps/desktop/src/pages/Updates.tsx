import { Card } from "../components/common";
import type { AppInfo } from "../types";

export function Updates({ info }: { info: AppInfo | null }) {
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
          <button className="btn" disabled title="לא הוגדר מפתח חתימה לעדכונים">בדוק עדכונים</button>
          <span className="badge bad">לא מוגדר</span>
        </div>
        <p className="hint">
          עדכון אוטומטי כבוי עד שיוגדר מפתח חתימה (Tauri updater) ומדיניות פרסום. ה־installer הנוכחי אינו חתום ב־Authenticode, ולכן Windows SmartScreen עשוי להזהיר.
          אין עדכון על כל push; רק release שעבר pipeline יוצע. ראה docs/RELEASE_AND_UPDATE.md.
        </p>
      </Card>
    </>
  );
}
