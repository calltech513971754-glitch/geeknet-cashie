import { Gauge, MessageSquare, PictureInPicture2, RefreshCw } from "lucide-react";
import { api, inTauri, type ClaudeUsageState } from "../api";
import { useEffect, useState } from "react";
import { tokens } from "../format";
import type { PlanAccountUsage, PlanWindow } from "../types";
import { Card, Empty, More, Pager, ProviderGlyph, useSize } from "./common";

const WINDOW_LABEL: Record<string, string> = {
  five_hour: "חלון 5 שעות",
  seven_day: "שבועי (7 ימים)",
  spend_limit: "מגבלת הוצאה",
};

const TOOL: Record<string, string> = { anthropic: "Claude Code", openai: "Codex", google: "Gemini CLI" };

/** Window name → label. A separate quota (e.g. per model) arrives as `window:name`. */
export function windowLabel(w: string, short = false): string {
  const [base, extra] = w.split(":");
  const known = short ? ({ five_hour: "5 שעות", seven_day: "שבועי", spend_limit: "הוצאה" } as Record<string, string>)[base] : WINDOW_LABEL[base];
  const label = known ?? (base.startsWith("codex_") ? "מכסה" : base);
  return extra ? `${label} · ${extra}` : label;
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
  if (a.account_id) return `חשבון ${a.account_id.slice(0, 8)}…`;
  return "מנוי שעוד לא זוהה";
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
  const tone = pct == null ? undefined : pct >= 90 ? "#e11d48" : pct >= 70 ? "#f59e0b" : "#14b8a6";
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
        <span className="plan-label">{windowLabel(w.window, true)}</span>
        <span className="progress"><span style={{ width: `${Math.min(100, pct ?? 0)}%`, background: tone }} /></span>
        {pct == null ? <span className="muted plan-pct">לא ידוע</span> : <strong className="ltr plan-pct" style={{ color: pct >= 90 ? tone : undefined }}>{Math.round(pct)}%</strong>}
        <span className="plan-reset">{compact ? (w.resets_at ? (w.reset_since_report ? "התאפס" : when(w.resets_at)) : idle ? "לא פעיל" : "לא ידוע") : reset}</span>
      </div>
      {!compact && more && <div className="hint plan-more">{more}</div>}
    </div>
  );
}

const USAGE_TEXT: Record<ClaudeUsageState["state"], string> = {
  never: "עוד לא נבדק. הבדיקה הראשונה רצה כחצי דקה אחרי הפעלת התוכנה.",
  busy: "בודק עכשיו…",
  ok: "מעודכן",
  login_needed: "צריך להתחבר ל־Claude Code במחשב הזה: פתח טרמינל, הרץ claude auth login והתחבר עם חשבון המנוי.",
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

// Heights in px; they must match .plan-account / .plan-window in styles.css.
const ACCOUNT_H = { roomy: 46, compact: 34 };
const WINDOW_H = { roomy: 42, compact: 24 };
const GAP = 8;
const accountHeight = (a: PlanAccountUsage, compact: boolean) => (compact ? ACCOUNT_H.compact : ACCOUNT_H.roomy) + Math.max(1, a.windows.length) * (compact ? WINDOW_H.compact : WINDOW_H.roomy);

/** Split accounts into pages that fit a box, filling `cols` columns row by row. */
export function fitAccounts(list: PlanAccountUsage[], box: { w: number; h: number } | null): { pages: PlanAccountUsage[][]; compact: boolean; cols: number } {
  if (!box) return { pages: [list], compact: false, cols: 1 };
  const cols = Math.max(1, Math.min(list.length, Math.floor((box.w + GAP) / 380)));
  const split = (compact: boolean) => {
    const pages: PlanAccountUsage[][] = [];
    let cur: PlanAccountUsage[] = [];
    let used = 0;
    for (let i = 0; i < list.length; i += cols) {
      const row = list.slice(i, i + cols);
      const h = Math.max(...row.map((a) => accountHeight(a, compact)));
      if (cur.length && used + GAP + h > box.h) { pages.push(cur); cur = []; used = 0; }
      used += (cur.length ? GAP : 0) + h;
      cur.push(...row);
    }
    if (cur.length) pages.push(cur);
    return pages;
  };
  const roomy = split(false);
  const fits = box.w / cols >= 430 && roomy.length <= 1 && roomy.flat().every((a) => accountHeight(a, false) <= box.h);
  return fits ? { pages: roomy, compact: false, cols } : { pages: split(true), compact: true, cols };
}

export function PlanUsage({ plans, provider }: { plans: PlanAccountUsage[]; provider: string | null }) {
  const [now, setNow] = useState(() => Date.now());
  const [page, setPage] = useState(0);
  const [box, size] = useSize<HTMLDivElement>();
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(id);
  }, []);
  const list = plans.filter((p) => !provider || p.provider === provider);
  const { pages, compact, cols } = fitAccounts(list, size);
  const at = Math.min(page, Math.max(0, pages.length - 1));
  return (
    <Card className="fit-card plan-card" title={<><Gauge size={18} /> מנויים ומכסות {list.length > 1 && <small className="not-tiny">({list.length} מנויים)</small>}</>}
      extra={<div className="row" style={{ gap: 6, flexWrap: "nowrap" }}>
        {inTauri && (!provider || provider === "anthropic") && <ModelUsageLine hasData={list.some((a) => a.provider === "anthropic" && a.windows.length > 0)} />}
        {inTauri && <button className="btn" onClick={() => api.openMiniWindow().catch(() => {})} title="חלון קטן שנשאר מעל כל החלונות" aria-label="חלון קטן"><PictureInPicture2 size={14} /><span className="wide-only">חלון קטן</span></button>}
        <More iconOnly title="מנויים ומכסות">
          <p>האחוזים ומועדי האיפוס מגיעים מ־Claude Code ומ־Codex עצמם. הספקים לא מפרסמים את גודל המכסה בטוקנים, ולכן "נספרו כאן" הוא מה שהאפליקציה ראתה בחלון, לא המכסה עצמה.</p>
          <p>האחוז לפי מודל (למשל Fable) נבדק כל 10 דקות דרך הפקודה <span className="ltr">/usage</span> של Claude Code, בלי לשלוח שאלה למודל ובלי לצרוך טוקנים.</p>
          {inTauri && <UsageAuto />}
          <p>מכסת Codex מופיעה לבד אחרי הבקשה הראשונה ב־Codex. ל־Gemini ול־Grok עדיין אין מקור למכסת מנוי, ולכן היא לא מוצגת.</p>
        </More>
      </div>}>
      <div className="fit" ref={box}>
        {list.length === 0 ? (
          <Empty>
            {provider === "google" || provider === "xai"
              ? `ל־${provider === "google" ? "Gemini" : "Grok"} אין מקור רשמי למכסת מנוי (לא באתר, לא באפליקציה למחשב), ולכן אי אפשר להציג כמה נשאר.`
              : "עדיין לא התקבל נתון מכסה. ב־Claude הוא מגיע למנויי Pro/Max/Ultra אחרי חיבור Claude Code, וב־Codex אחרי הבקשה הראשונה."}
          </Empty>
        ) : (
          <div className={`plans ${compact ? "compact" : ""}`} style={{ gridTemplateColumns: `repeat(${cols}, minmax(0, 1fr))` }}>
            {(pages[at] ?? []).map((a) => (
              <div key={`${a.provider}:${a.account_id ?? "?"}`} className="plan-account" data-testid="plan-account">
                <div className="plan-head" title={`הערכים נמסרו על ידי ${TOOL[a.provider] ?? a.provider} מתוך המנוי שלך; אינם הערכה של האפליקציה`}>
                  <ProviderGlyph p={a.provider} size={17} /> <strong className={a.account_label ? "ltr" : ""} title={accountTitle(a)}>{accountTitle(a)}</strong>
                  {a.source === "demo" && <span className="badge muted nodot">הדגמה</span>}
                  <span className="hint plan-conv" title={a.last_session_name ?? undefined}><MessageSquare size={12} /> {a.sessions} שיחות{a.last_session_name ? <> · אחרונה: <strong>{a.last_session_name}</strong></> : null}</span>
                </div>
                {a.windows.length === 0 ? <div className="plan-window hint" title="Claude מדווחת אחוז מכסה רק ל־Claude Code שמחובר לחשבון הזה (שורת הסטטוס או /usage)">אחוז מכסה: לא ידוע לחשבון הזה (Claude Code שמחובר אליו עוד לא דיווח)</div> : a.windows.map((w) => <WindowRow key={w.window} w={w} now={now} tool={TOOL[a.provider] ?? a.provider} compact={compact} />)}
                {a.requests_7d ? <div className="hint plan-week" data-testid="plan-week">7 ימים אחרונים (ספירה כאן): {tokens(a.tokens_7d ?? 0)} טוקנים ב־{a.requests_7d} בקשות{a.requests_without_tokens_7d ? ` · ${a.requests_without_tokens_7d} בלי נתון` : ""}</div> : null}
              </div>
            ))}
          </div>
        )}
      </div>
      <Pager page={at} pages={pages.length} label={`עמוד ${at + 1} מתוך ${pages.length}`} onPage={setPage} />
    </Card>
  );
}
