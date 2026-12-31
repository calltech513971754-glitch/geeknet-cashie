// Duet (Anthropic) and Dot (OpenAI) on the subscription card.
// Duet: until 8 January 2027 most personal plans and Teams get a weekly Duet credit, used before the plan's own limits. claude.ai's
// usage page shows it; the browser extension reads it there. After the credit, Duet uses the plan's limits.
// Dot: a separate allowance that no program can read, so it stays unknown.
// Sources (read 2026-12-31): support.claude.com 18709048, 17631495 and 11647753; help.openai.com 20001530 and 20001625.
import { Bot, ExternalLink } from "lucide-react";
import { useState } from "react";
import { biz } from "../bizApi";
import { CLAUDE_USAGE_URL } from "../resets";
import type { PlanAccountUsage } from "../types";
import { More } from "./common";

const CHATGPT_USAGE_URL = "https://chatgpt.com/codex/settings/usage";

/** Plans that do not include the agent. An unknown plan is not called "without". */
const WITHOUT: Record<string, string[]> = { anthropic: ["free"], openai: ["free", "go"] };

/** Windows of Duet's own meter (crates/core/src/claudepage.rs). */
export const DUET_WEEK = "seven_day:Duet";
export const DUET_DAY = "one_day:Duet";
/** 8 January 2027, 23:59 Pacific time. */
export const DUET_CREDIT_END = Date.parse("2027-01-09T07:59:00Z");

const usd = (v: string | null) => (v == null ? "לא ידוע" : `$${v.replace(/\.00$/, "")}`);
const clock = (iso: string) => {
  const d = new Date(iso), t = d.toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });
  return d.toDateString() === new Date().toDateString() ? t : `${d.getDate()}.${d.getMonth() + 1} ${t}`;
};

/** `null` = this maker has no such agent, or it already reports a quota for it, which then has a row of its own. */
export function agentQuota(a: Pick<PlanAccountUsage, "provider" | "plan" | "windows" | "duet">, now = Date.now()): { name: string; text: string } | null {
  const name = a.provider === "anthropic" ? "Duet" : a.provider === "openai" ? "Dot" : null;
  if (!name) return null;
  if (a.duet) return { name, text: `${usd(a.duet.week.used_usd)} מתוך ${usd(a.duet.week.limit_usd)} · נקרא ${clock(a.duet.week.observed_at)}` };
  if (a.windows.some((w) => w.window.includes(":") && /(^|[-_ ])(duet|dots?)([-_ ]|$)/i.test(w.window.slice(w.window.indexOf(":") + 1)))) return null;
  const plan = a.plan?.toLowerCase();
  if (plan && WITHOUT[a.provider].includes(plan)) return { name, text: "לא כלול בתוכנית הזאת" };
  if (name === "Duet" && plan === "enterprise") return { name, text: "לא ידוע אם פעיל בארגון" };
  if (name === "Dot") return { name, text: "מכסה נפרדת: לא ידוע" };
  if (now < DUET_CREDIT_END) return { name, text: "קרדיט נפרד: לא ידוע" };
  return { name, text: a.windows.length ? "כלול באחוזים שלמעלה" : "כלול במכסת Claude" };
}

/** `short` = the name alone, for a card with no free line; the full words are in the tooltip and the dialog. */
export function AgentLine({ a, short = false }: { a: PlanAccountUsage; short?: boolean }) {
  const [msg, setMsg] = useState<string | null>(null);
  const q = agentQuota(a);
  if (!q) return null;
  const duet = q.name === "Duet";
  const open = () => biz.openSafeUrl(duet ? CLAUDE_USAGE_URL : CHATGPT_USAGE_URL).then(() => setMsg("הדף נפתח בדפדפן")).catch((e) => setMsg(String(e)));
  return (
    <More title={`${q.name}\u200F · ${q.text}`} className={`plan-agent ${short ? "short" : ""}`} label={short ? (a.duet ? `${q.name} ${clock(a.duet.week.observed_at)}` : q.name) : <><Bot size={13} aria-hidden /> <strong>{q.name}</strong> <span>{q.text}</span></>}>
      <div dir="rtl">
      {duet ? <>
        {a.duet ? <ul className="plain-list">
          <li>השבוע: <strong className="ltr">{usd(a.duet.week.used_usd)} / {usd(a.duet.week.limit_usd)}</strong>{a.duet.week.resets_at && ` · איפוס ${clock(a.duet.week.resets_at)}`}</li>
          {a.duet.day && <li>24 שעות: <strong className="ltr">{usd(a.duet.day.used_usd)} / {usd(a.duet.day.limit_usd)}</strong>{a.duet.day.resets_at && ` · איפוס ${clock(a.duet.day.resets_at)}`}</li>}
          <li>נקרא מדף השימוש ב־{clock(a.duet.week.observed_at)}. המספר מתעדכן כשפותחים את הדף בדפדפן עם התוסף.</li>
        </ul> : <p>כדי לראות כאן את המספר, פתח את דף השימוש של Claude בדפדפן שבו התוסף של GeekNet_Cashier מותקן (גרסה 0.2.7 ומעלה), בחשבון הזה. Claude Code לא מוסר אותו.</p>}
        <p>עד 8.1.2027 יש לרוב המנויים קרדיט שבועי ל־Duet, בנפרד מהמכסה. Duet משתמש קודם בו, ורק כשהוא נגמר, או כשמגיעים למגבלת 24 השעות, הוא עובר למכסה של המנוי.</p>
        <p>הקרדיט לא מכסה הכול: למשל שיחות Claude Code ש־Duet פותח נספרות במכסה הרגילה, באחוזים שבכרטיס.</p>
        <p className="hint">Duet כלול ב־Pro, Max, Ultra ו־Team, במדינות שבהן הוא זמין. ב־Enterprise רק לפי בקשה של הארגון.</p>
      </> : <>
        <p>ל־Dot יש מכסה נפרדת לעבודה שהוא עושה בעצמו. OpenAI לא מפרסמת את הגודל שלה ולא מוסרת לתוכנות אחרות כמה נשאר, ולכן היא מופיעה כאן כ"לא ידוע".</p>
        <ul className="plain-list">
          <li>עבודה של Dot עצמו: לא יורדת כרגע מהמכסה של ChatGPT ו־Codex. ב־Plus יש לה מגבלה יומית.</li>
          <li>משימה ש־Dot פותח ב־ChatGPT Work או ב־Codex: נספרת במכסה הרגילה, באחוזים שבכרטיס.</li>
          <li>כשהמכסה שלו נגמרת אפשר להמשיך לדבר איתו, אבל הוא לא פותח משימות חדשות עד האיפוס.</li>
        </ul>
        <p className="hint">Dot כלול ב־Plus, Pro ו־Business. בארגונים זה תלוי בהגדרות.</p>
      </>}
      <p><button className="btn" onClick={open}><ExternalLink size={14} aria-hidden /> {duet ? "דף השימוש של Claude" : "דף השימוש של ChatGPT ו־Codex"}</button></p>
      {msg && <p role="status">{msg}</p>}
      <p className="hint">לפי דפי העזרה של {duet ? "Anthropic" : "OpenAI"}, נכון ל־31.12.2026.</p>
      </div>
    </More>
  );
}
