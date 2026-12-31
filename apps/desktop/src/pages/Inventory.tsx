// Computers and Projects: aggregated from collected activity (read-only views).
import { useEffect, useState } from "react";
import { api } from "../api";
import { Card, Empty, Loading } from "../components/common";
import { money, stamp, tokens } from "../format";
import type { EnvComponent, RequestRow } from "../types";

function aggregate(rows: RequestRow[], key: (r: RequestRow) => string | null) {
  const m = new Map<string, { n: number; cost: number; costMissing: number; tok: number; tokMissing: number; last: string }>();
  for (const r of rows) {
    const k = key(r) ?? "לא ידוע";
    const e = m.get(k) ?? { n: 0, cost: 0, costMissing: 0, tok: 0, tokMissing: 0, last: r.first_seen_at };
    e.n++;
    if (r.cost_amount != null) e.cost += Number(r.cost_amount); else e.costMissing++;
    if (r.usage.input_total != null && r.usage.output_total != null) e.tok += r.usage.input_total + r.usage.output_total; else e.tokMissing++;
    if (r.first_seen_at > e.last) e.last = r.first_seen_at;
    m.set(k, e);
  }
  return [...m.entries()];
}

function AggTable({ rows, keyFn, title }: { rows: RequestRow[] | null; keyFn: (r: RequestRow) => string | null; title: string }) {
  if (rows == null) return <Loading />;
  const agg = aggregate(rows, keyFn);
  return agg.length === 0 ? <Empty>אין נתונים</Empty> : (
    <div className="table-wrap" style={{ maxHeight: 420 }}>
      <table>
        <thead><tr><th>{title}</th><th>בקשות</th><th>טוקנים (ידועים)</th><th>עלות (ידועה)</th><th>ללא עלות</th><th>אחרון</th></tr></thead>
        <tbody>{agg.map(([k, e]) => (
          <tr key={k}><td><bdi>{k}</bdi></td><td>{e.n.toLocaleString("en-US")}</td><td><bdi>{e.tokMissing === e.n ? "לא ידוע" : tokens(e.tok)}</bdi></td><td><bdi>{e.costMissing === e.n ? "לא ידוע" : money(String(e.cost))}</bdi></td><td>{e.costMissing}</td><td>{stamp(e.last)}</td></tr>
        ))}</tbody>
      </table>
    </div>
  );
}

export function Computers() {
  const [rows, setRows] = useState<RequestRow[] | null>(null);
  const [env, setEnv] = useState<EnvComponent[] | null>(null);
  useEffect(() => { api.listRequests({ limit: 1000 }).then(setRows); }, []);
  return (
    <>
      <div className="page-head"><h2>מחשבים</h2></div>
      <Card title="רכיבים במחשב זה" extra={<button className="btn outline" onClick={() => api.probeEnvironment().then(setEnv)}>בדוק</button>}>
        {env == null ? <Empty>לחץ "בדוק" לזיהוי Claude Code, Docker, WSL ו־Node</Empty> : env.length === 0 ? <Empty>זמין באפליקציה בלבד</Empty> : (
          <table><tbody>{env.map((c) => (
            <tr key={c.name}><td><strong>{c.name}</strong></td><td>{c.detected ? <span className="badge ok">זוהה</span> : <span className="badge muted">לא זוהה</span>}</td><td className="ltr">{c.detail}</td><td className="hint">{c.support_he}</td></tr>
          ))}</tbody></table>
        )}
        <p className="hint">זיהוי רכיב אינו מעיד על תמיכה מלאה בו. חיבור מחשבים נוספים (pairing מוצפן) מתוכנן ואינו זמין בגרסה זו.</p>
      </Card>
      <Card className="fill" title="פעילות לפי מחשב"><AggTable rows={rows} keyFn={(r) => r.machine} title="מחשב" /></Card>
    </>
  );
}

export function Projects() {
  const [rows, setRows] = useState<RequestRow[] | null>(null);
  useEffect(() => { api.listRequests({ limit: 1000 }).then(setRows); }, []);
  return (
    <>
      <div className="page-head"><h2>פרויקטים</h2></div>
      <Card className="fill" title="פעילות לפי פרויקט">
        <AggTable rows={rows} keyFn={(r) => r.project_label ?? r.project} title="פרויקט" />
        <p className="hint">הפרויקט מזוהה אוטומטית לפי תיקיית העבודה של Claude Code (שם תיקיית ה־git או התיקייה בלבד, לא הנתיב המלא) אחרי הפעלת הניטור במסך הבית ופתיחת סשן חדש, או לפי שדה הפרויקט בהפעלה מנוהלת. פעילות ללא שיוך מוצגת כ"לא ידוע".</p>
      </Card>
    </>
  );
}
