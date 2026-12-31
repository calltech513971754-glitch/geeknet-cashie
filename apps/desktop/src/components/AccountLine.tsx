// Beside each subscription: is it the account signed in on this computer, its plan, this month's use, and its reset.
import { CalendarDays, ExternalLink, RotateCcw } from "lucide-react";
import { useState, type ReactNode } from "react";
import { biz } from "../bizApi";
import { tokens } from "../format";
import { CLAUDE_USAGE_URL, resetsApi, usableReset, useResetWords } from "../resets";
import type { PlanAccountUsage } from "../types";
import { More } from "./common";
import { windowLabel } from "./PlanUsage";
import { ResetDialog, type ResetTarget } from "./ResetDialog";

const PLAN: Record<string, string> = { max: "Max", ultra: "Ultra", pro: "Pro", plus: "Plus", go: "Go", free: "Free", team: "Team", business: "Business", enterprise: "Enterprise" };
export const planName = (p: string) => PLAN[p.toLowerCase()] ?? p;
const usd = (v: string | null | undefined) => (v == null ? null : `$${Number(v).toFixed(2)}`);
const full = (iso: string) => new Date(iso).toLocaleString("he-IL", { weekday: "short", day: "2-digit", month: "2-digit", year: "numeric", hour: "2-digit", minute: "2-digit" });

/** This month: what was counted here, the maker's own number for the account, and the cost, real and estimated apart. */
export function MonthMore({ a, label }: { a: PlanAccountUsage; label: ReactNode }) {
  const m = a.month;
  return (
    <More title={`שימוש החודש · ${a.account_label ?? a.owner_email ?? "המנוי"}`} label={<><CalendarDays size={12} aria-hidden /> {label}</>} className="plan-money plan-month">
      <dl className="kv" data-testid="month-facts">
        <dt>נספר במחשב הזה</dt><dd>{a.tokens_month == null || (m && m.tokens == null && m.requests > 0) ? "לא ידוע" : <><bdi>{tokens(a.tokens_month)}</bdi> טוקנים ב־{(a.requests_month ?? 0).toLocaleString("en-US")} בקשות</>}</dd>
        <dt>בכל המחשבים, לפי היצרן</dt><dd>{a.month_tokens_maker == null ? "היצרן לא מוסר את זה כאן" : <><bdi>{tokens(a.month_tokens_maker)}</bdi> טוקנים</>}</dd>
        <dt>עלות API אמיתית</dt><dd>{usd(m?.api_usd) ? <bdi className="ltr">{usd(m?.api_usd)}</bdi> : "אין"}</dd>
        <dt>אומדן לפי מחירי API</dt><dd>{usd(m?.estimate_usd) ? <><bdi className="ltr">≈{usd(m?.estimate_usd)}</bdi> (כלול במנוי, לא חיוב נוסף)</> : "לא ידוע"}</dd>
      </dl>
      {m && m.requests_without_cost > 0 && <p className="hint">בקשות בלי מחיר ידוע, שלא נכללו בסכום: {m.requests_without_cost.toLocaleString("en-US")}.</p>}
      <p className="hint">"API אמיתי" הוא מה שעבר דרך החיבור של האפליקציה ל־API או שהספק חייב עליו. החודש נספר מה־1 בחודש. במנוי חודשי אין מחיר לכל בקשה, ולכן האומדן רק מראה כמה אותו שימוש היה עולה ב־API.</p>
    </More>
  );
}

function ResetPart({ a, onChanged }: { a: PlanAccountUsage; onChanged: () => void }) {
  const w = useResetWords();
  const [ask, setAsk] = useState<ResetTarget | null>(null);
  const [msg, setMsg] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const saved = a.provider === "openai" ? a.resets : null;
  const next = usableReset(saved);
  const can = a.provider === "openai" && a.connected === true && a.account_id != null && next !== undefined;
  const check = async () => {
    setBusy(true); setMsg(null);
    try { const s = await resetsApi.refresh(); if (s.state !== "ok") setMsg("הבדיקה לא הצליחה. צריך ש־Codex יהיה מותקן ומחובר במחשב הזה."); onChanged(); } catch (e) { setMsg(String(e)); }
    setBusy(false);
  };
  const start = () => setAsk({ accountId: a.account_id, creditId: next?.id ?? null, who: a.account_label ?? a.owner_email ?? null, expiresAt: next?.expires_at ?? null });
  const dates = a.windows.filter((x) => x.resets_at && !x.reset_since_report);
  return (
    <>
      {can && <button className="btn primary plan-reset-btn" onClick={start} data-testid="use-reset"><RotateCcw size={13} aria-hidden /> {w.use}{saved!.available > 1 ? ` (${saved!.available})` : ""}</button>}
      <More title={`איפוס · ${a.account_label ?? a.owner_email ?? "המנוי"}`} label={<><RotateCcw size={13} aria-hidden /> {can ? "פרטים" : "איפוס"}</>} className="plan-reset-btn">
        <h4>האיפוס הבא</h4>
        {dates.length ? <ul className="plain-list">{dates.map((x) => <li key={x.window}><bdi>{windowLabel(x.window, false, x)}</bdi>: {full(x.resets_at!)}</li>)}</ul> : <p>מועד האיפוס לא ידוע כרגע.</p>}
        {a.provider === "openai" && <>
          <h4>איפוסים ששמורים בחשבון</h4>
          {saved == null ? <p>לא ידוע. הנתון מגיע מ־Codex שמחובר לחשבון הזה במחשב הזה.</p>
            : saved.available <= 0 ? <p>אין כרגע איפוס שמור בחשבון הזה.</p>
              : <ul className="plain-list">{saved.items.map((r) => <li key={r.id}>{r.expires_at ? `בתוקף עד ${full(r.expires_at)}` : "בלי מועד תפוגה ידוע"}</li>)}{saved.available > saved.items.length && <li>ועוד {saved.available - saved.items.length}</li>}</ul>}
          <p><button className="btn" disabled={busy} onClick={check}>{busy ? "בודק…" : "בדיקה עכשיו"}</button></p>
        </>}
        {a.provider === "anthropic" && <>
          <h4>איפוס לפי בקשה</h4>
          <p>Anthropic מאפשרת איפוס רק בדף שלה. אם יש לחשבון איפוס, הוא מופיע שם. אם לא מופיע כפתור איפוס, אין כרגע איפוס בחשבון.</p>
          <p><button className="btn primary" onClick={() => biz.openSafeUrl(CLAUDE_USAGE_URL).then(() => setMsg("הדף נפתח בדפדפן")).catch((e) => setMsg(String(e)))}><ExternalLink size={14} aria-hidden /> פתיחת דף השימוש של Claude</button></p>
          <p className="hint">צריך להיכנס שם עם אותו חשבון{a.account_label ? <>: <bdi>{a.account_label}</bdi></> : null}.</p>
        </>}
        {(a.provider === "google" || a.provider === "xai") && <>
          <h4>איפוס לפי בקשה</h4>
          <p>{a.provider === "google" ? "Google לא מאפשרת איפוס לפי בקשה." : "ל־Grok אין איפוס שאפשר לבצע מתוך תוכנה אחרת."} המכסה מתאפסת לבד במועד שלמעלה.</p>
        </>}
        {msg && <p role="status">{msg}</p>}
      </More>
      {ask && <ResetDialog target={ask} onClose={(o) => { setAsk(null); if (o) onChanged(); }} />}
    </>
  );
}

export function AccountLine({ a, onChanged }: { a: PlanAccountUsage; onChanged: () => void }) {
  const [cls, text] = a.connected === true ? ["ok", "מחובר במחשב הזה"] : a.connected === false ? ["muted", "לא מחובר כאן"] : ["muted", "חיבור לא ידוע"];
  return (
    <div className="plan-status" data-testid="plan-status">
      <span className={`badge ${cls}`}>{text}</span>
      {a.plan && <bdi className="plan-name">{planName(a.plan)}</bdi>}
      <span className="plan-actions">{a.connected !== false && <ResetPart a={a} onChanged={onChanged} />}</span>
    </div>
  );
}
