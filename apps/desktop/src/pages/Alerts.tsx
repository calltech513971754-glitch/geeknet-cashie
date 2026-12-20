import { useEffect, useState } from "react";
import { api } from "../api";
import { Card, Certainty, Empty } from "../components/common";
import { stamp } from "../format";
import type { AlertRow } from "../types";

export function Alerts({ refreshKey }: { refreshKey: number }) {
  const [list, setList] = useState<AlertRow[]>([]);
  const [all, setAll] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const load = () => api.listAlerts(all).then(setList).catch((e) => setMsg(String(e)));
  useEffect(() => { load(); }, [all, refreshKey]);
  return (
    <>
      <div className="page-head">
        <h2>התראות וצריכה חריגה</h2>
        <div className="row">
          <label className="row"><input type="checkbox" checked={all} onChange={(e) => setAll(e.target.checked)} /> כולל שטופלו</label>
          <button className="btn outline" onClick={async () => { try { setMsg(`נמצאו ${await api.scanAnomalies()} ממצאים`); } catch (e) { setMsg(String(e)); } load(); }}>סרוק עכשיו</button>
        </div>
      </div>
      <p className="hint">מנוע דטרמיניסטי, ללא מודל AI. צריכה גבוהה אינה כשלעצמה בזבוז. {msg}</p>
      {list.length === 0 && <Card><Empty>אין התראות פתוחות</Empty></Card>}
      <div className="fill-list">
      {list.map((a) => (
        <Card key={a.id} title={<>{a.title} <Certainty kind={a.certainty === "reported" ? "reported" : "estimated"} /></>} extra={!a.acknowledged && <button className="btn" onClick={() => api.ackAlert(a.id).then(load)}>סמן כטופל</button>}>
          <dl className="kv">
            <dt>ראיה</dt><dd>{a.evidence}</dd>
            <dt>חלון זמן</dt><dd>{a.window_secs ? `${Math.round(a.window_secs / 60)} דקות` : "—"}</dd>
            <dt>סף</dt><dd className="ltr">{a.threshold ?? "—"}</dd>
            <dt>פעולה מוצעת</dt><dd>{a.suggested_action ?? "—"}</dd>
            <dt>נוצר</dt><dd>{stamp(a.created_at)}</dd>
          </dl>
        </Card>
      ))}
      </div>
    </>
  );
}
