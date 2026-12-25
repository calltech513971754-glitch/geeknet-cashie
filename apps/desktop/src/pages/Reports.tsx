import { Download } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { Card } from "../components/common";
import { capabilities, capLabel, type CapStatus } from "../capabilities";
import { providerName } from "../i18n";
import type { AuditRow, BillingRow } from "../types";
import { money, stamp } from "../format";

const short: Record<CapStatus, string> = { tested: "נבדק", fixture: "דוגמה", unverified: "לא אומת", planned: "מתוכנן", unsupported: "לא נתמך" };
const cls: Record<CapStatus, string> = { tested: "ok", fixture: "warn", unverified: "warn", planned: "muted", unsupported: "bad" };
const cols: [keyof (typeof capabilities)[0], string][] = [["measure", "מדידה"], ["actualModel", "מודל בפועל"], ["billing", "עלות"], ["subscription", "מנוי"], ["history", "היסטוריה"], ["destination", "יעד חיבור"], ["stop", "עצירה"], ["hardBudget", "תקציב קשיח"]];

const ACTION: Record<string, string> = {
  account_add: "חשבון נוסף", account_key_set: "מפתח API נשמר", account_check: "בדיקת חיבור לחשבון", account_disconnect: "חשבון נותק", account_delete: "חשבון נמחק",
  subscription_add: "מנוי נוסף", subscription_link: "מנוי קושר לשימוש", session_control: "שליטה בשיחה", conv_timer_anonymous: "טיימר שיחה ללא לקוח", fx_fetch: "עדכון שערי מטבע",
  claude_usage_check: "בדיקת מכסת Claude", claude_settings_refresh: "רענון הגדרות Claude Code", grok_telemetry_apply: "חיבור Grok Build", antigravity_statusline_apply: "חיבור Antigravity",
  alert_raised: "התראה נפתחה", alert_decision: "החלטה על התראה", run_stop: "עצירת הפעלה", run_transition: "שינוי מצב הפעלה", client_update: "עדכון לקוח", bank_entry: "רישום בבנק שעות", billing_decision: "החלטת חיוב",
};

export function Reports() {
  const [msg, setMsg] = useState<string | null>(null);
  const [audit, setAudit] = useState<AuditRow[]>([]);
  const [billing, setBilling] = useState<BillingRow[]>([]);
  const [tab, setTab] = useState<"export" | "billing" | "caps" | "audit">("export");
  const [capProvider, setCapProvider] = useState<string>("anthropic");
  useEffect(() => { api.auditLog().then(setAudit).catch(() => {}); api.billingOverview(31).then(setBilling).catch(() => {}); }, []);
  return (
    <>
      <div className="page-head"><h2>דוחות</h2></div>
      <div className="card tabs settings-tabs" role="tablist" aria-label="סוגי דוחות">
        {([["export", "יצוא"], ["billing", "התאמה מול חיוב"], ["caps", "מפת יכולות"], ["audit", "יומן ביקורת"]] as const).map(([k, label]) => (
          <button key={k} role="tab" aria-selected={tab === k} className={`tab ${tab === k ? "active" : ""}`} onClick={() => setTab(k)}>{label}</button>
        ))}
      </div>
      {tab === "export" && <Card title="יצוא">
        <div className="row">
          <button className="btn primary" onClick={async () => { try { setMsg(`נשמר: ${await api.exportCsv({})}`); } catch (e) { setMsg(String(e)); } }}><Download size={15} /> יצוא CSV (UTF-8)</button>
          <span className="hint">ללא מפתחות, ללא תוכן שיחות; תאים שמתחילים ב־= + - @ מנוטרלים נגד הזרקת נוסחאות.</span>
        </div>
        {msg && <div className="hint ltr" role="status">{msg}</div>}
      </Card>}
      {tab === "billing" && <Card className="fill" title="התאמה מול חיוב הספק">
        {billing.length === 0 ? (
          <p className="hint">אין נתוני חיוב מיובאים. בחשבון מסוג Admin של Anthropic או OpenAI לחץ "ייבא חיוב". הסכומים מוצגים להשוואה בלבד ואינם מתווספים לעלויות הבקשות.</p>
        ) : (
          <div className="table-wrap" style={{ maxHeight: 360 }}>
            <table>
              <thead><tr><th>תאריך</th><th>ספק</th><th>לפי הספק</th><th>אומדן מהבקשות</th><th>הפרש</th><th>בקשות ללא עלות</th></tr></thead>
              <tbody>{billing.map((b) => {
                const diff = b.currency === "USD" ? (Number(b.billed) - Number(b.estimated_from_requests)).toFixed(4) : null;
                return (
                  <tr key={b.provider + b.period_start + (b.account_id ?? "")}>
                    <td className="ltr">{b.period_start.slice(0, 10)}</td>
                    <td>{providerName[b.provider] ?? b.provider}</td>
                    <td className="ltr">{b.currency === "USD" ? money(b.billed) : `${b.billed} ${b.currency}`}</td>
                    <td className="ltr">{money(b.estimated_from_requests)}</td>
                    <td className="ltr">{diff === null ? "לא ידוע" : money(diff)}</td>
                    <td>{b.requests_without_cost}</td>
                  </tr>
                );
              })}</tbody>
            </table>
          </div>
        )}
        <p className="hint">הפרש חיובי הוא בדרך כלל פעילות שלא עברה דרך המערכת (למשל מחשב אחר או כלי לא מנוטר). דוח הספק מתעדכן באיחור של עד כמה שעות.</p>
      </Card>}
      {tab === "caps" && <Card className="fill" title={<>מפת יכולות (לפי בדיקה, לא לפי כוונה)</>}
        extra={<div className="seg" role="tablist" aria-label="ספק">
          {[...new Set(capabilities.map((c) => c.provider))].map((p) => (
            <button key={p} role="tab" aria-selected={capProvider === p} className={`seg-btn ${capProvider === p ? "active" : ""}`} style={{ padding: "0 14px" }} onClick={() => setCapProvider(p)}>{providerName[p] ?? p}</button>
          ))}
        </div>}>
        <div className="cap-list">
          {capabilities.filter((c) => c.provider === capProvider).map((c) => (
            <div key={c.provider + c.channel} className="cap-row" title={c.note}>
              <strong>{c.channel}</strong>
              <div className="cap-badges">
                {cols.map(([k, l]) => { const v = c[k] as CapStatus; return <span key={k} className="cap-item"><span className="hint" style={{ margin: 0 }}>{l}</span> <span className={`badge nodot ${cls[v]}`} style={{ fontSize: 11 }} title={capLabel[v]}>{short[v]}</span></span>; })}
              </div>
            </div>
          ))}
        </div>
        <p className="hint" style={{ marginBottom: 0 }}>
          {(Object.keys(short) as CapStatus[]).map((k) => <span key={k} style={{ marginInlineEnd: 12 }}><span className={`badge nodot ${cls[k]}`} style={{ fontSize: 11 }}>{short[k]}</span> = {capLabel[k]}</span>)}
          · הסבר לכל שורה: עמוד עליה עם העכבר.
        </p>
      </Card>}
      {tab === "audit" && <Card className="fill" title="יומן ביקורת">
        <div className="table-wrap">
          <table>
            <thead><tr><th>זמן</th><th>מי</th><th>פעולה</th><th>יעד</th><th>תוצאה</th></tr></thead>
            <tbody>{audit.map((a) => <tr key={a.id}><td>{stamp(a.at)}</td><td>{a.actor === "user" ? "משתמש" : a.actor === "system" ? "המערכת" : a.actor}</td><td title={a.action}><bdi>{ACTION[a.action] ?? a.action}</bdi></td><td title={a.target}><bdi>{a.target.slice(0, 40)}{a.target.length > 40 ? "…" : ""}</bdi></td><td>{a.result}</td></tr>)}</tbody>
          </table>
        </div>
      </Card>}
    </>
  );
}
