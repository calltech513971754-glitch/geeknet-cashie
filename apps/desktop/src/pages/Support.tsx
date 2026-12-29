// Support: report a fault straight from the app, and the numbers of the reports sent from this computer.
import { Bug, LifeBuoy } from "lucide-react";
import { useEffect, useState } from "react";
import { Card, Empty } from "../components/common";
import { sentReports, type SentReport } from "../components/BugReport";
import { stamp } from "../format";

export function Support({ onReport, refreshKey }: { onReport: () => void; refreshKey: number }) {
  const [list, setList] = useState<SentReport[] | null>(null);
  useEffect(() => { sentReports().then(setList).catch(() => setList([])); }, [refreshKey]);
  return (
    <>
      <div className="page-head"><h2>תמיכה</h2></div>
      <Card title={<><LifeBuoy size={18} aria-hidden /> דיווח על תקלה</>}>
        <p>כותבים מה קרה, מצרפים צילום של המסך ושולחים. הדיווח מגיע ישר ל־GeekNet, בלי לפתוח אתר ובלי להתחבר לשום חשבון.</p>
        <button className="btn primary" onClick={onReport}><Bug size={16} aria-hidden /> דיווח על תקלה</button>
        <p className="hint">בצילום אפשר למחוק פרטים לפני השליחה. הדיווחים נבדקים כל לילה ב־00:00.</p>
      </Card>
      <Card title="דיווחים שנשלחו מהמחשב הזה">
        {list?.length ? (
          <table data-testid="sent-reports">
            <thead><tr><th style={{ width: 190 }}>מספר</th><th>מה קרה</th><th style={{ width: 90 }}>תמונה</th><th style={{ width: 130 }}>נשלח</th></tr></thead>
            <tbody>{list.map((r) => <tr key={r.id}><td><bdi className="ltr">{r.id}</bdi></td><td dir="auto">{r.what}</td><td>{r.has_image ? "צורפה" : "אין"}</td><td className="muted">{stamp(r.at)}</td></tr>)}</tbody>
          </table>
        ) : <Empty>{list ? "עוד לא נשלחו דיווחים. דיווח שיישלח יופיע כאן עם המספר שלו." : "טוען את הדיווחים…"}</Empty>}
      </Card>
    </>
  );
}
