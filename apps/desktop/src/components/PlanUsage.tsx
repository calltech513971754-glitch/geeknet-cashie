import { Users, Gauge, MessageSquare, PictureInPicture2, RefreshCw } from "lucide-react";
import { api, inTauri, type ClaudeUsageState } from "../api";
import { useEffect, useState } from "react";
import { cleanName, tokens } from "../format";
import type { PlanAccountUsage, PlanExtra, PlanWindow } from "../types";
import { ClaudeAccountsButton } from "./ClaudeAccounts";
import { AccountLine, MonthMore } from "./AccountLine";
import { AgentLine, agentQuota, DUET_CREDIT_END, DUET_DAY, DUET_WEEK } from "./AgentQuota";
import { resetsApi } from "../resets";
import { Card, Empty, Loading, More, Pager, ProviderGlyph, useSize } from "./common";

const WINDOW_LABEL: Record<string, string> = {
  five_hour: "חלון 5 שעות",
  seven_day: "שבועי (7 ימים)",
  spend_limit: "מגבלת הוצאה",
};

const TOOL: Record<string, string> = { anthropic: "Claude Code", openai: "Codex", google: "Antigravity CLI", xai: "דף Usage & Billing של Grok" };

/** Every subscription the app knows about gets a card, even before any quota arrived (unknown, with the reason). */
const ALL_PROVIDERS = ["anthropic", "openai", "google", "xai"] as const;
const PROVIDER_NAME: Record<string, string> = { anthropic: "Claude", openai: "ChatGPT · Codex", google: "Gemini · Antigravity", xai: "Grok" };
const SHORT_NAME: Record<string, string> = { anthropic: "Claude", openai: "ChatGPT", google: "Gemini · Antigravity", xai: "Grok" };
const MISSING_WHY: Record<string, string> = {
  anthropic: "עוד לא התקבל נתון מכסה. הוא מגיע למנויי Pro/Max/Ultra אחרי חיבור Claude Code (הגדרות).",
  openai: "המכסה (5 שעות ושבועית) תופיע לבד אחרי הבקשה הראשונה ב־Codex במחשב הזה. ChatGPT באתר ובאפליקציה לא מדווח מכסה.",
  google: "הפעל בהגדרות את \"קריאה מתוך Antigravity\" (כשהתוכנה פתוחה במחשב), או הגדר את Antigravity CLI. האתר של Gemini לא מוסר מכסה.",
  xai: "פתח בדפדפן (עם התוסף) את הדף Usage & Billing של Grok, והאחוז השבועי ומועד האיפוס יופיעו כאן. Grok לא מוסר אותם בשום דרך אחרת. הטוקנים של Grok Build נספרים בכל מקרה.",
};
const MISSING = "missing";
/** A card with requests but no quota read yet: what brings the percentage (Claude has its own text). */
const NO_QUOTA: Record<string, string> = { xai: "פתח בדפדפן את דף Usage & Billing של Grok (התוסף קורא ממנו רק את האחוז ומועד האיפוס)." };
const NO_QUOTA_SHORT: Record<string, string> = { xai: "פתח בדפדפן את Usage & Billing של Grok" };

/** A quota read in the last 15 minutes counts as live. */
export const LIVE_MS = 15 * 60_000;

/** Latest time any window of the account was read. Duet's comes from another place and has a read time of its own. */
export function lastRead(a: PlanAccountUsage): string | null {
  return a.windows.filter((w) => w.window !== DUET_WEEK && w.window !== DUET_DAY).reduce<string | null>((m, w) => (!m || w.observed_at > m ? w.observed_at : m), null);
}

/** "חי · נקרא בשעה 20:22" / "נקרא לאחרונה ב׳ 16.12 09:10". */
export function readText(a: PlanAccountUsage, now: number): { text: string; live: boolean } | null {
  const at = lastRead(a);
  if (!at) return null;
  const t = new Date(at).getTime();
  if (!Number.isFinite(t)) return null;
  const live = now - t < LIVE_MS;
  return { live, text: live ? `חי · נקרא בשעה ${new Date(at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })}` : `נקרא לאחרונה ${when(at)}` };
}

const num = (v: string | null | undefined) => (v == null || v.trim() === "" ? null : Number(v));

/** Monthly cost the user entered: plan price + extensions bought this calendar month. null = nothing entered. */
export function monthCost(e: PlanExtra | null | undefined, now: Date): { price: number | null; ext: number; total: number; cur: string } | null {
  if (!e) return null;
  const price = num(e.monthly_price);
  const ext = e.extensions.filter((x) => { const d = new Date(x.at); return d.getFullYear() === now.getFullYear() && d.getMonth() === now.getMonth(); }).reduce((s, x) => s + (num(x.amount) ?? 0), 0);
  if (price == null && ext === 0) return null;
  return { price, ext, total: (price ?? 0) + ext, cur: e.currency || "USD" };
}

const money = (n: number, cur: string) => `${cur === "ILS" ? "₪" : cur === "USD" ? "$" : cur + " "}${Number.isInteger(n) ? n : n.toFixed(2)}`;

/** Price + extensions dialog of one card. */
function PlanMoney({ a, onSaved }: { a: PlanAccountUsage; onSaved: () => void }) {
  const [price, setPrice] = useState(a.extra?.monthly_price ?? "");
  const [cur, setCur] = useState(a.extra?.currency ?? "USD");
  const [amt, setAmt] = useState("");
  const [note, setNote] = useState("");
  const [msg, setMsg] = useState<string | null>(null);
  const exts = a.extra?.extensions ?? [];
  const save = (extensions = exts) => {
    const extra: PlanExtra | null = price.trim() === "" && extensions.length === 0 ? null : { monthly_price: price.trim() || null, currency: cur, extensions };
    api.setPlanExtra(a.provider, a.account_id, extra).then(() => { setMsg("נשמר"); onSaved(); }).catch((e) => setMsg(String(e)));
  };
  const c = monthCost(a.extra, new Date());
  return (
    <More title={`מחיר והרחבות · ${accountTitle(a)}`} label={c ? money(c.total, c.cur) + " החודש" : "מחיר והרחבות"} className="plan-money">
      <p className="hint">הספקים לא מוסרים מחיר או הרחבות לתוכנות אחרות, ולכן ממלאים כאן ידנית. הרחבה (חבילה מורחבת, שדרוג, קרדיט נוסף) נכנסת לחישוב החודש שבו נקנתה.</p>
      <p className="row" style={{ gap: 6 }}>
        <label>מחיר חודשי <input className="input ltr" style={{ width: 90 }} inputMode="decimal" value={price} onChange={(e) => setPrice(e.target.value)} /></label>
        <select className="input" value={cur} onChange={(e) => setCur(e.target.value)}><option>USD</option><option>ILS</option><option>EUR</option></select>
        <button className="btn" onClick={() => save()}>שמור</button>
      </p>
      <p className="row" style={{ gap: 6 }}>
        <label>הרחבה <input className="input ltr" style={{ width: 90 }} inputMode="decimal" placeholder="סכום" value={amt} onChange={(e) => setAmt(e.target.value)} /></label>
        <input className="input" placeholder="למשל שדרוג ל־Max" value={note} onChange={(e) => setNote(e.target.value)} />
        <button className="btn" disabled={!amt.trim() || !(Number(amt) >= 0)} onClick={() => { save([...exts, { at: new Date().toISOString(), amount: amt.trim(), note: note.trim() || null }]); setAmt(""); setNote(""); }}>הוסף הרחבה</button>
      </p>
      {exts.length > 0 && <ul className="plan-ext-list">{exts.map((x, i) => (
        <li key={i}>{when(x.at)} · <strong className="ltr">{money(num(x.amount) ?? 0, cur)}</strong>{x.note ? ` · ${x.note}` : ""} <button className="btn" onClick={() => save(exts.filter((_, j) => j !== i))}>מחק</button></li>
      ))}</ul>}
      {c && <p>החודש: מחיר {c.price == null ? "לא הוזן" : money(c.price, c.cur)} + הרחבות {money(c.ext, c.cur)} = <strong>{money(c.total, c.cur)}</strong></p>}
      {msg && <p className="hint">{msg}</p>}
    </More>
  );
}

/** Window name → label. A separate quota (e.g. per model) arrives as `window:name`. */
export function windowLabel(w: string, short = false, win?: Pick<PlanWindow, "resets_at" | "observed_at">): string {
  const [base, raw] = w.split(":");
  const known = short ? ({ five_hour: "5 שעות", seven_day: "שבועי", spend_limit: "הוצאה" } as Record<string, string>)[base] : WINDOW_LABEL[base];
  // Codex without a window length: a reset about a month after the reading is the monthly quota (Free / Go plans)
  const days = win?.resets_at && win.observed_at ? (new Date(win.resets_at).getTime() - new Date(win.observed_at).getTime()) / 86400000 : NaN;
  const label = known ?? (base.startsWith("codex_") ? (days > 20 ? "חודשי" : days > 3 ? "שבועי" : "מכסה") : base);
  const extra = raw ? quotaGroup(raw) : "";
  return extra ? `${label} · ${extra}` : label;
}

/** Quota bucket id → readable model group: Antigravity's "gemini-5h" / "3p-weekly", Codex limit ids. */
export function quotaGroup(id: string): string {
  const l = id.toLowerCase();
  if (l.startsWith("gemini")) return "Gemini";
  if (l.startsWith("3p")) return "Claude/GPT";
  if (l === "grok-bot") return "Grok Bot";
  // drop the window part that the label already says
  const rest = id.replace(/[-_ ]?(5h|five[-_ ]?hours?|weekly|week|7d|seven[-_ ]?days?)$/i, "").replace(/^codex[-_]?/i, "");
  return rest;
}

/** Antigravity also sells Claude and GPT models, with a quota of their own. Until it is used there is nothing to show. */
const unusedThirdParty = (w: PlanWindow) => /:3p/i.test(w.window) && w.used_percentage === 0 && !w.resets_at;

/** Duet's row stands last. A reading whose week has passed says nothing about the new one (the credit may be over), so it is dropped.
 *  The 24-hour cap has no row; the Duet dialog shows it. */
function withDuet(a: PlanAccountUsage): PlanAccountUsage {
  const live = (name: string) => a.windows.find((w) => w.window === name && !w.reset_since_report) ?? null;
  const rest = a.windows.filter((w) => w.window !== DUET_WEEK && w.window !== DUET_DAY);
  if (rest.length === a.windows.length) return a;
  const week = Date.now() < DUET_CREDIT_END ? live(DUET_WEEK) : null;
  return week ? { ...a, windows: [...rest, week], duet: { week, day: live(DUET_DAY) } } : { ...a, windows: rest };
}

/** Antigravity windows for display: Gemini first, 5 hours before weekly; the Claude/GPT quota only once it was used. The status line and `agy usage` may spell one
 *  bucket differently ("gemini_5h" / "gemini-5h"): only the newest reading is shown. Other providers: unchanged. */
export function tidyPlan(a: PlanAccountUsage): PlanAccountUsage {
  if (a.provider === "anthropic") return withDuet(a);
  if (a.provider !== "google") return a;
  const newest = new Map<string, PlanWindow>();
  for (const w of a.windows) {
    const key = w.window.toLowerCase().replace(/[-_ ]+/g, "-");
    const cur = newest.get(key);
    if (!cur || w.observed_at > cur.observed_at) newest.set(key, w);
  }
  const rank = (w: PlanWindow) => {
    const [base, id = ""] = w.window.split(":");
    const g = quotaGroup(id);
    return `${g === "Gemini" ? 0 : 1}:${g}:${base === "five_hour" ? 0 : base === "seven_day" ? 1 : 2}`;
  };
  return { ...a, windows: [...newest.values()].filter((w) => !unusedThirdParty(w)).sort((x, y) => rank(x).localeCompare(rank(y))) };
}

/** "בעוד 1:25 ש׳" / "בעוד 3 ימים" — relative to `now`. */
export function untilText(iso: string, now: number): string {
  const ms = new Date(iso).getTime() - now;
  if (!Number.isFinite(ms)) return "";
  if (ms <= 0) return "עבר";
  const mins = Math.round(ms / 60000);
  if (mins < 60) return `בעוד ${mins} דק׳`;
  const h = Math.floor(mins / 60);
  if (h < 48) return `בעוד ${h}:${String(mins % 60).padStart(2, "0")} ש׳`;
  return `בעוד ${Math.round(h / 24)} ימים`;
}

function when(iso: string): string {
  const d = new Date(iso);
  if (Number.isNaN(d.getTime())) return iso;
  const hm = d.toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" });
  if (d.toDateString() === new Date().toDateString()) return hm;
  const day = d.toLocaleDateString("he-IL", { weekday: "short" }).replace(/^יום\s*/, "");
  return `${day} ${d.getDate()}.${d.getMonth() + 1} ${hm}`;
}

export function accountTitle(a: PlanAccountUsage): string {
  if (a.account_label) return a.account_label;
  const name = SHORT_NAME[a.provider];
  const owner = a.owner_name || a.owner_email;
  if (owner) return name ? `${name.split(" · ")[0]} · ${owner}` : owner;
  if (a.account_id) return name ? `${name} · ${a.account_id.slice(0, 8)}` : `חשבון ${a.account_id.slice(0, 8)}…`;
  return name ?? "מנוי שעוד לא זוהה";
}

/** Where the owner's name on a card comes from, when the provider did not report the account. */
export function ownerHint(a: PlanAccountUsage): string | null {
  if (a.account_label || !(a.owner_name || a.owner_email)) return null;
  return `על שם: ${[a.owner_name, a.owner_email].filter(Boolean).join(" · ")} (לפי המנוי שהגדרת במסך מנויים${a.account_id ? ` · מזהה ${a.account_id.slice(0, 8)}` : ""})`;
}

/** Tokens counted here inside the window, split by model (our own count: the plan reports one % per window). */
export function byModelText(w: PlanWindow): string | null {
  const bm = w.by_model ?? [];
  if (bm.length === 0) return null;
  return "לפי מודל (ספירה כאן): " + bm.slice(0, 4).map((m) => `${m.model ?? "לא ידוע"} ${m.share_percentage == null ? "—" : Math.round(m.share_percentage) + "%"}`).join(", ") + (bm.length > 4 ? ` +${bm.length - 4}` : "");
}

/** One quota on one line (label, bar, percent, reset); with room, a second line adds what is left and what was counted here. */
function WindowRow({ w, now, tool, compact }: { w: PlanWindow; now: number; tool: string; compact: boolean }) {
  const pct = w.used_percentage;
  const tone = pct == null ? undefined : pct >= 90 ? "var(--red)" : pct >= 70 ? "var(--warn)" : "var(--ok)";
  // 0% and no reset time: the provider reports that no window is running (it starts with the next request)
  const idle = !w.resets_at && pct === 0;
  const reset = w.resets_at
    ? w.reset_since_report
      ? `התאפס ${when(w.resets_at)} · ממתין לנתון חדש מ־${tool}`
      : `איפוס ${when(w.resets_at)}`
    : idle ? "אין חלון פעיל כרגע" : "מועד האיפוס לא ידוע";
  const more = [
    w.resets_at && !w.reset_since_report ? untilText(w.resets_at, now) : null,
    pct != null ? `נותרו ${Math.round(w.remaining_percentage ?? 0)}%` : null,
    w.used_usd != null && w.limit_usd != null ? `$${w.used_usd} / $${w.limit_usd}` : null,
    w.tokens_in_window != null ? `נספרו כאן ${tokens(w.tokens_in_window)} טוקנים ב־${w.requests_in_window} בקשות${w.requests_without_tokens ? ` (${w.requests_without_tokens} בלי ספירה)` : ""}` : null,
    byModelText(w),
  ].filter(Boolean).join(" · ");
  return (
    <div className="plan-window" data-testid={`plan-${w.window}`} title={[reset, more].filter(Boolean).join(" · ")}>
      <div className="plan-line">
        <span className="plan-label">{windowLabel(w.window, true, w)}</span>
        <span className="progress"><span style={{ width: `${Math.min(100, pct ?? 0)}%`, background: tone }} /></span>
        {pct == null ? <span className="muted plan-pct">לא ידוע</span> : <strong className="ltr plan-pct" style={{ color: pct >= 90 ? tone : undefined }}>{Math.round(pct)}%</strong>}
        <span className="plan-reset">{compact ? (w.resets_at ? (w.reset_since_report ? "התאפס" : when(w.resets_at)) : idle ? "לא פעיל" : "לא ידוע") : reset}</span>
      </div>
      {!compact && more && <div className="hint plan-more">{more}</div>}
    </div>
  );
}

const USAGE_TEXT: Record<ClaudeUsageState["state"], string> = {
  never: "עוד לא נבדק. הבדיקה הראשונה רצה כחצי דקה אחרי הפעלת האפליקציה.",
  busy: "בודק עכשיו…",
  ok: "מעודכן",
  login_needed: "Claude Code במחשב הזה לא מחובר לחשבון. אפשר להתחבר מהכפתור \"הוספת חשבון Claude\".",
  not_found: "Claude Code לא נמצא במחשב הזה, ולכן אין אחוז לפי מודל.",
  no_report: "גרסת Claude Code או סוג המנוי לא מדווחים אחוז לפי מודל.",
  charged: "הבדיקה נעצרה: הפקודה הגיעה למודל וצרכה מהמכסה. היא לא תרוץ שוב לבד.",
  error: "הבדיקה נכשלה",
};

const USAGE_SHORT: Partial<Record<ClaudeUsageState["state"], string>> = {
  login_needed: "נדרשת התחברות", charged: "הבדיקה נעצרה", error: "הבדיקה נכשלה", not_found: "אין אחוז לפי מודל", no_report: "אין אחוז לפי מודל",
};

/** Check of the weekly percent per model: comes from Claude Code's own /usage command (no model call).
 *  Sits in the card header so it never takes room from the quotas: a refresh button, or — when there is a problem — a button
 *  that names it and opens the full text. `hasData` = percentages from an earlier check are on screen. */
export function ModelUsageLine({ hasData = false }: { hasData?: boolean }) {
  const [u, setU] = useState<ClaudeUsageState | null>(null);
  const [busy, setBusy] = useState(false);
  useEffect(() => {
    const load = () => api.claudeUsageState().then(setU).catch(() => setU(null));
    load();
    const id = setInterval(load, 60_000);
    return () => clearInterval(id);
  }, []);
  if (!u) return null;
  const refresh = async () => {
    setBusy(true);
    try { const r = await api.claudeUsageRefresh(); setU({ ...r, auto: u.auto }); } catch (e) { setU({ state: "error", detail: String(e), auto: u.auto }); }
    setBusy(false);
  };
  const at = u.at && u.state === "ok" ? ` (${new Date(u.at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })})` : "";
  const problem = busy ? undefined : USAGE_SHORT[u.state];
  const text = busy ? USAGE_TEXT.busy : u.state === "never" && hasData ? "מוצג הנתון האחרון, בדיקה חדשה בקרוב" : `${USAGE_TEXT[u.state]}${at}${u.state === "error" && u.detail ? `: ${u.detail}` : ""}`;
  const button = <button className="btn" disabled={busy} onClick={refresh} title={text}><RefreshCw size={14} className={busy ? "spin" : ""} /> {u.state === "charged" ? "נסה שוב" : "רענן"}</button>;
  return (
    <span className="model-usage" data-testid="model-usage">
      {problem ? (
        <More title="אחוז שבועי לפי מודל (Claude)" label={problem} className={u.state === "login_needed" || u.state === "charged" || u.state === "error" ? "danger" : ""}>
          <p>{text}</p>
          <p>{button}</p>
        </More>
      ) : <><span className="hint wide-only">{text}</span>{button}</>}
    </span>
  );
}

/** Switch for the automatic 10-minute check (in the card's "more" dialog). */
function UsageAuto() {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => { api.claudeUsageState().then((u) => setOn(u.auto ?? true)).catch(() => setOn(null)); }, []);
  if (on == null) return null;
  return (
    <p><label className="row" style={{ gap: 6 }}>
      <input type="checkbox" checked={on} onChange={(e) => { const v = e.target.checked; api.setClaudeUsageAuto(v).then(() => setOn(v)).catch(() => {}); }} /> בדיקה אוטומטית כל 10 דקות
    </label></p>
  );
}

/** The same kind of switch for Codex: account, quotas and saved resets are read from Codex itself, with no question to a model. */
function CodexAuto() {
  const [on, setOn] = useState<boolean | null>(null);
  useEffect(() => { resetsApi.state().then((u) => setOn(u.auto ?? true)).catch(() => setOn(null)); }, []);
  if (on == null) return null;
  return (
    <p><label className="row" style={{ gap: 6 }}>
      <input type="checkbox" checked={on} onChange={(e) => { const v = e.target.checked; resetsApi.setAuto(v).then(() => setOn(v)).catch(() => {}); }} /> קריאת החשבון, המכסות והאיפוסים השמורים מ־Codex כל 10 דקות
    </label></p>
  );
}

/** The words that a narrow card leaves out (the icon and the title say them there), so that the number stays whole. */
const roomyWords = (text: string, words: string) => { const at = text.indexOf(words); return at < 0 ? text : <>{text.slice(0, at)}<span className="roomy-words">{words}</span>{text.slice(at + words.length)}</>; };

/** Read time + live state, and this month's count / money. */
function PlanFoot({ a, now, onSaved }: { a: PlanAccountUsage; now: number; onSaved: () => void }) {
  const r = readText(a, now);
  const usd = (v: string | null | undefined, mark: string) => (v == null || Number(v) <= 0 ? null : `${mark}$${Number(v) < 10 ? Number(v).toFixed(2) : Number(v).toFixed(0)}`);
  const cost = [usd(a.month?.api_usd, ""), usd(a.month?.estimate_usd, "≈")].filter(Boolean).join(" + ");
  const counted = a.month && a.month.tokens == null && a.month.requests > 0 ? null : a.tokens_month;
  const seen = counted || (a.month_tokens_maker ?? counted); // nothing counted here, but the maker knows of use elsewhere
  const month = seen != null || cost ? `החודש: ${seen != null ? tokens(seen) : "לא ידוע"}${cost ? ` · ${cost}` : ""}` : "החודש: לא ידוע";
  return (
    <div className="hint plan-foot" data-testid="plan-foot">
      {r && <span className={r.live ? "plan-live" : "plan-stale"} title={r.text} data-testid="plan-read">{r.live && <span className="live-dot" aria-hidden />}{roomyWords(r.text, r.live ? "נקרא בשעה " : "נקרא לאחרונה ")}</span>}
      <MonthMore a={a} label={<><span className="roomy-words">{month}</span><span className="tight-words" aria-hidden>{seen != null || !cost ? month.replace("החודש: ", "").split(" · ")[0] : cost}</span></>} />
      {inTauri ? <PlanMoney a={a} onSaved={onSaved} /> : (() => { const c = monthCost(a.extra, new Date(now)); return c ? <span>{money(c.total, c.cur)} החודש</span> : null; })()}
    </div>
  );
}

// Heights in px; they must match .plan-account / .plan-window in styles.css.
const ACCOUNT_H = { roomy: 96, compact: 82 };
const WINDOW_H = { roomy: 42, compact: 24 };
const GAP = 8;
const COL_W = 380;
const COL_NARROW = 272;
const COL_SLIM = 196;
const MISSING_H = { roomy: 106, compact: 84 };
const WEEK_H = 20; // the "7 days" line; in a compact card it moves into the foot
const AGENT_H = 20; // the Duet / Dot line
const accountHeight = (a: PlanAccountUsage, compact: boolean, agents = false) => (agents && agentQuota(a) ? AGENT_H : 0) + (a.source === MISSING ? MISSING_H[compact ? "compact" : "roomy"]
  : (compact ? ACCOUNT_H.compact : ACCOUNT_H.roomy) + Math.max(1, a.windows.length) * (compact ? WINDOW_H.compact : WINDOW_H.roomy) + (!compact && a.requests_7d ? WEEK_H : 0));

/** Height of a page of cards, `cols` in a row. */
export function pageHeight(page: PlanAccountUsage[], cols: number, compact: boolean, agents = false): number {
  let h = 0;
  for (let i = 0; i < page.length; i += cols) h += (i ? GAP : 0) + Math.max(...page.slice(i, i + cols).map((a) => accountHeight(a, compact, agents)));
  return h;
}

/** The layout never changes because of the Duet / Dot line: it gets a line of its own only where one is free,
 *  otherwise (`inline`) its name alone stands in the card's head. */
export function fitWithAgents(list: PlanAccountUsage[], box: { w: number; h: number } | null) {
  const plain = fitAccounts(list, box), own = fitAccounts(list, box, true);
  const same = own.compact === plain.compact && own.cols === plain.cols && own.pages.length === plain.pages.length && own.pages.every((p, i) => p.length === plain.pages[i].length);
  return { ...plain, inline: !same || (box != null && own.pages.some((p) => pageHeight(p, own.cols, own.compact, true) > box.h)) };
}

/** Split accounts into pages that fit a box, filling `cols` columns row by row. `agents` = with room for the Duet / Dot line. */
export function fitAccounts(list: PlanAccountUsage[], box: { w: number; h: number } | null, agents = false): { pages: PlanAccountUsage[][]; compact: boolean; cols: number } {
  if (!box) return { pages: [list], compact: false, cols: 1 };
  const fit = (min: number) => Math.max(1, Math.min(list.length, Math.floor((box.w + GAP) / min)));
  const cols = fit(COL_W);
  const split = (compact: boolean, cols: number) => {
    const pages: PlanAccountUsage[][] = [];
    let cur: PlanAccountUsage[] = [];
    let used = 0;
    for (let i = 0; i < list.length; i += cols) {
      const row = list.slice(i, i + cols);
      const h = Math.max(...row.map((a) => accountHeight(a, compact, agents)));
      if (cur.length && used + GAP + h > box.h) { pages.push(cur); cur = []; used = 0; }
      used += (cur.length ? GAP : 0) + h;
      cur.push(...row);
    }
    if (cur.length) pages.push(cur);
    return pages;
  };
  const roomy = split(false, cols);
  const fits = box.w / cols >= 430 && roomy.length <= 1 && roomy.flat().every((a) => accountHeight(a, false, agents) <= box.h);
  if (fits) return { pages: roomy, compact: false, cols };
  const pages = split(true, cols);
  // two accounts on two pages look like one that was forgotten: narrower columns first, pages only when that isn't enough
  // (the slim card, name and percentages alone, is for a window where not even two narrow ones stand side by side)
  for (const more of [fit(COL_NARROW), ...(fit(COL_NARROW) === 1 ? [fit(COL_SLIM)] : [])]) {
    const narrow = pages.length > 1 && more > cols ? split(true, more) : pages;
    if (narrow.length < pages.length) return { pages: narrow, compact: true, cols: more };
  }
  return { pages, compact: true, cols };
}

export function PlanUsage({ plans, provider, loading = false, onChanged }: { plans: PlanAccountUsage[]; provider: string | null; loading?: boolean; onChanged?: () => void }) {
  const [now, setNow] = useState(() => Date.now());
  const [page, setPage] = useState(0);
  const [others, setOthers] = useState(false);
  const [box, size] = useSize<HTMLDivElement>();
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(id);
  }, []);
  const all = plans.filter((p) => !provider || p.provider === provider);
  // the owner sees the accounts signed in on this computer; the others only when he asks for them
  const away = all.filter((p) => p.connected === false).length;
  const real = all.filter((p) => others || p.connected !== false).map(tidyPlan);
  const missing: PlanAccountUsage[] = ALL_PROVIDERS.filter((p) => (!provider || p === provider) && !real.some((a) => a.provider === p))
    .map((p) => ({ provider: p, account_id: null, account_label: PROVIDER_NAME[p], organization_id: null, sessions: 0, last_session_name: null, windows: [], source: MISSING }));
  const list = [...real, ...missing];
  const { pages, compact, cols, inline } = fitWithAgents(list, size);
  const narrow = compact && size != null && (size.w + GAP) / cols < COL_W;
  const at = Math.min(page, Math.max(0, pages.length - 1));
  return (
    <Card className="fit-card plan-card" title={<><Gauge size={18} /> מנויים ומכסות {real.length > 1 && <small className="not-tiny">({real.length} מנויים)</small>}</>}
      extra={<div className="row" style={{ gap: 6, flexWrap: "nowrap" }}>
        {away > 0 && <button className="btn" aria-pressed={others} onClick={() => setOthers(!others)} aria-label={others ? "רק המחוברים" : `חשבונות אחרים (${away})`} title={others ? "הצגת החשבונות שמחוברים במחשב הזה בלבד" : "חשבונות שלא מחוברים עכשיו במחשב הזה"}><Users size={14} aria-hidden /><span className="wide-only">{others ? "רק המחוברים" : "חשבונות אחרים"}</span>{others ? null : ` (${away})`}</button>}
        {inTauri && (!provider || provider === "anthropic") && <ModelUsageLine hasData={list.some((a) => a.provider === "anthropic" && a.windows.length > 0)} />}
        {inTauri && (!provider || provider === "anthropic") && <ClaudeAccountsButton />}
        {inTauri && <button className="btn" onClick={() => api.openMiniWindow().catch(() => {})} title="חלון קטן שנשאר מעל כל החלונות" aria-label="חלון קטן"><PictureInPicture2 size={14} /><span className="wide-only">חלון קטן</span></button>}
        <More iconOnly title="מנויים ומכסות">
          <p>האחוזים ומועדי האיפוס מגיעים מ־Claude Code ומ־Codex עצמם. הספקים לא מפרסמים את גודל המכסה בטוקנים, ולכן "נספרו כאן" הוא מה שהאפליקציה ראתה בחלון, לא המכסה עצמה.</p>
          <p>האחוז לפי מודל (למשל Fable) נבדק כל 10 דקות דרך הפקודה <span className="ltr">/usage</span> של Claude Code, בלי לשלוח שאלה למודל ובלי לצרוך טוקנים.</p>
          {inTauri && <UsageAuto />}
          {inTauri && <CodexAuto />}
          <p>מוצגים החשבונות שמחוברים במחשב הזה. "איפוס" ליד כל מנוי מראה את המועדים, וב־Codex אפשר להשתמש משם באיפוס ששמור בחשבון.</p>
          <p>ל־Duet יש כרגע קרדיט נפרד, שנקרא מדף השימוש של Claude כשהוא פתוח בדפדפן עם התוסף (רק סכומים, אחוז שבועי ומועדי איפוס). ל־Dot יש מכסה נפרדת, ש־OpenAI לא מוסרת. לחיצה על השורה שלהם בכרטיס מסבירה מה נספר איפה.</p>
          <p>מכסת Codex מופיעה לבד אחרי הבקשה הראשונה ב־Codex. מכסת Antigravity נקראת מהפקודה <span className="ltr">agy usage</span>. ב־Antigravity אפשר לבחור גם מודלים של Claude ו־GPT, ויש להם שם מכסה נפרדת. היא לא קשורה למנויי Claude ו־ChatGPT שלך, ומופיעה בכרטיס כ־Claude/GPT רק אחרי שהשתמשת בה. אחוז Grok נקרא מהדף Usage & Billing של Grok כשהוא פתוח בדפדפן עם התוסף (רק האחוז, מועד האיפוס ושם המנוי).</p>
        </More>
      </div>}>
      <div className="fit" ref={box}>
        {loading ? <Loading /> : list.length === 0 ? (
          <Empty>
            {provider === "google" || provider === "xai"
              ? `ל־${provider === "google" ? "Gemini" : "Grok"} אין מקור רשמי למכסת מנוי (לא באתר, לא באפליקציה למחשב), ולכן אי אפשר להציג כמה נשאר.`
              : "עדיין לא התקבל נתון מכסה. ב־Claude הוא מגיע למנויי Pro/Max/Ultra אחרי חיבור Claude Code, וב־Codex אחרי הבקשה הראשונה."}
          </Empty>
        ) : (
          <div className={`plans ${compact ? "compact" : ""} ${narrow ? "narrow" : ""} ${narrow && (size.w + GAP) / cols < COL_NARROW ? "slim" : ""}`} style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
            {(pages[at] ?? []).map((a) => (
              <div key={`${a.provider}:${a.account_id ?? a.account_label ?? "?"}:${a.source}`} className={`plan-account ${a.source === MISSING ? "missing" : ""}`} data-testid={a.source === MISSING ? "plan-missing" : "plan-account"}>
                <div className="plan-head" title={`הערכים נמסרו על ידי ${TOOL[a.provider] ?? a.provider} מתוך המנוי שלך; אינם הערכה של האפליקציה`}>
                  <ProviderGlyph p={a.provider} size={17} /> <strong dir="auto" title={ownerHint(a) ?? accountTitle(a)}>{accountTitle(a)}</strong>
                  {inline && <AgentLine a={a} short />}
                  {a.source === "demo" && <span className="badge muted nodot">הדגמה</span>}
                  {a.source !== MISSING && (a.sessions > 0 || cleanName(a.last_session_name)) && <span className="hint plan-conv" title={cleanName(a.last_session_name) ?? undefined}><MessageSquare size={12} /> {a.sessions} שיחות{cleanName(a.last_session_name) ? <> · אחרונה: <strong>{cleanName(a.last_session_name)}</strong></> : null}</span>}
                </div>
                {a.source !== MISSING && <AccountLine a={a} onChanged={() => onChanged?.()} />}
                {a.source === MISSING ? <div className="plan-window hint plan-missing" title={MISSING_WHY[a.provider]}>מכסה: לא ידוע · {MISSING_WHY[a.provider]}</div> : a.windows.length === 0 ? (NO_QUOTA[a.provider] ? <div className="plan-window hint plan-noquota" title={NO_QUOTA[a.provider]}>אחוז מכסה: לא ידוע · {NO_QUOTA_SHORT[a.provider] ?? NO_QUOTA[a.provider]}</div> : <div className="plan-window hint plan-noquota" title="Claude מדווחת אחוז מכסה רק ל־Claude Code שמחובר לחשבון הזה (שורת הסטטוס או /usage)">אחוז מכסה: עוד לא התקבל לחשבון הזה</div>) : a.windows.map((w) => <WindowRow key={w.window} w={w} now={now} tool={TOOL[a.provider] ?? a.provider} compact={compact} />)}
                {!inline && <AgentLine a={a} />}
                {a.source !== MISSING && <PlanFoot a={a} now={now} onSaved={() => onChanged?.()} />}
                {!compact && a.requests_7d ? <div className="hint plan-week" data-testid="plan-week" title="נספר באפליקציה הזאת, לא נמסר מהספק">7 ימים אחרונים: {tokens(a.tokens_7d ?? 0)} טוקנים ב־{a.requests_7d.toLocaleString("en-US")} בקשות{a.requests_without_tokens_7d ? ` · ${a.requests_without_tokens_7d} בלי נתון` : ""}</div> : null}
              </div>
            ))}
          </div>
        )}
      </div>
      <Pager page={at} pages={loading ? 1 : pages.length} label={`עמוד ${at + 1} מתוך ${pages.length}`} onPage={setPage} />
    </Card>
  );
}
