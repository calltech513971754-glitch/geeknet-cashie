import { Play, Square } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { Card, Empty, More, StateBadge } from "../components/common";
import { stamp } from "../format";
import type { ManagedRun } from "../types";

export function Agents({ refreshKey }: { refreshKey: number }) {
  const [runs, setRuns] = useState<ManagedRun[]>([]);
  const [label, setLabel] = useState("Claude Code");
  const [program, setProgram] = useState("claude");
  const [args, setArgs] = useState("");
  const [project, setProject] = useState("");
  const [cwd, setCwd] = useState("");
  const [provider, setProvider] = useState("anthropic");
  const [msg, setMsg] = useState<string | null>(null);
  const [viaGateway, setViaGateway] = useState(false);
  const [runtime, setRuntime] = useState<"host" | "docker" | "wsl">("host");
  const [target, setTarget] = useState("");
  const load = () => api.listRuns().then(setRuns).catch((e) => setMsg(String(e)));
  useEffect(() => { load(); }, [refreshKey]);

  const launch = async () => {
    try {
      await api.launchManaged({ label, program, args: args.trim() ? args.trim().split(/\s+/) : [], provider, project: project || undefined, cwd: cwd || undefined, viaGateway: runtime === "host" && viaGateway, runtime, target: target.trim() || undefined });
      setMsg("הופעל תחת בקרה. רק עץ התהליכים הזה יעצר בלחיצה על עצור.");
    } catch (e) { setMsg(String(e)); }
    load();
  };
  const stopNow = async (id: string) => {
    try { setMsg(`נעצר מייד: ${await api.stopRunNow(id)}. כל עץ התהליכים של הסוכן הופסק בלי המתנה. בקשה שכבר נשלחה לספק עשויה להיות מחויבת.`); } catch (e) { setMsg(String(e)); }
    load();
  };
  const stop = async (id: string) => {
    try { setMsg(`תוצאה: ${await api.stopRun(id)}. זו עצירה מקומית; בקשה שכבר נשלחה לספק עשויה להמשיך ולהיות מחויבת.`); } catch (e) { setMsg(String(e)); }
    load();
  };

  return (
    <>
      <div className="page-head"><h2>סוכנים והפעלה מנוהלת</h2></div>
      <Card title="הפעלת כלי תחת בקרה" extra={<More title="הפעלת כלי תחת בקרה"><p>ב־Claude Code המערכת מזריקה משתני טלמטריה לריצה זו בלבד ומשייכת אותה לפרויקט. ב־Windows התהליך משויך ל־Job Object; עצירה פונה רק אליו ולצאצאיו. ב־Docker הקונטיינר מסומן בתווית ייחודית לריצה ונעצר רק הוא; ב־WSL נעצרת רק קבוצת התהליכים של הריצה. לעולם לא נעצרים כל Docker או כל WSL. טלמטריה מתוך Docker/WSL עדיין לא מחוברת.</p></More>}>
        <div className="form">
          <label>שם<input value={label} onChange={(e) => setLabel(e.target.value)} /></label>
          <label>תוכנית<input className="ltr" value={program} onChange={(e) => setProgram(e.target.value)} /></label>
          <label>ארגומנטים<input className="ltr" value={args} onChange={(e) => setArgs(e.target.value)} /></label>
          <label>ספק
            <select value={provider} onChange={(e) => setProvider(e.target.value)}>
              <option value="anthropic">Claude</option><option value="openai">OpenAI</option><option value="google">Gemini</option><option value="xai">Grok</option>
            </select>
          </label>
          <label>פרויקט<input value={project} onChange={(e) => setProject(e.target.value)} /></label>
          <label>תיקייה<input className="ltr" value={cwd} onChange={(e) => setCwd(e.target.value)} placeholder="C:\Projects\..." /></label>
          <label>סביבה
            <select value={runtime} onChange={(e) => setRuntime(e.target.value as "host" | "docker" | "wsl")}>
              <option value="host">המחשב הזה</option><option value="docker">קונטיינר Docker</option><option value="wsl">WSL</option>
            </select>
          </label>
          {runtime !== "host" && <label>{runtime === "docker" ? "Image" : "הפצה (ריק = ברירת מחדל)"}<input className="ltr" value={target} onChange={(e) => setTarget(e.target.value)} placeholder={runtime === "docker" ? "python:3.12-slim" : "Ubuntu"} /></label>}
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }} title="הבקשות עוברות דרך ה־gateway המקומי: חסם תקציב קשיח ומתג עצירה חלים לפני השליחה">
            <input type="checkbox" checked={viaGateway && runtime === "host"} disabled={runtime !== "host"} onChange={(e) => setViaGateway(e.target.checked)} /> דרך ה־gateway (חסם תקציב קשיח)
          </label>
          <button className="btn primary" onClick={launch} disabled={!label.trim() || (runtime === "docker" ? !target.trim() : !program.trim())} title={!label.trim() ? "חסר שם" : runtime === "docker" && !target.trim() ? "חסר image" : !program.trim() && runtime !== "docker" ? "חסרה תוכנית" : undefined}><Play size={15} /> הפעל</button>
        </div>
        {msg && <div className="hint" role="status">{msg}</div>}
      </Card>
      <Card className="fill" title={`ריצות (${runs.length})`}>
        {runs.length === 0 ? <Empty>אין ריצות מנוהלות</Empty> : (
          <div className="table-wrap" style={{ maxHeight: 420 }}>
            <table>
              <thead><tr><th>שם</th><th>פרויקט</th><th>PID</th><th>מצב</th><th>עודכן</th><th>פעולה</th></tr></thead>
              <tbody>
                {[...runs].sort((a, b) => Number(b.state === "running") - Number(a.state === "running")).map((r) => (
                  <tr key={r.id}>
                    <td>{r.label}<div className="hint ltr">{r.command}</div></td>
                    <td>{r.project ?? "—"}</td>
                    <td className="ltr">{r.pid ?? "—"}</td>
                    <td><StateBadge state={r.state} /></td>
                    <td>{stamp(r.updated_at)}</td>
                    <td>{r.state === "running" ? (
                      <span className="row" style={{ gap: 6 }}>
                        <button className="btn danger" onClick={() => stopNow(r.id)} title="עוצר מייד את כל עץ התהליכים של הסוכן, בלי המתנה"><Square size={14} /> עצירה מיידית</button>
                        <button className="btn" onClick={() => stop(r.id)} title="מבקש מהסוכן להיסגר בצורה מסודרת, ואחרי 10 שניות עוצר בכוח">עצירה מסודרת</button>
                      </span>
                    ) : <button className="btn ghost-muted" disabled title="הריצה אינה פעילה">—</button>}</td>
                  </tr>
                ))}
              </tbody>
            </table>
          </div>
        )}
        <p className="hint">ריצות שהיו פעילות לפני הפעלה מחדש של האפליקציה מסומנות "לא ידוע" ואינן מופעלות מחדש.</p>
      </Card>
    </>
  );
}
