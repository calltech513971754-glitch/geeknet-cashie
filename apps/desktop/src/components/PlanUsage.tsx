import { Gauge, MessageSquare, PictureInPicture2, RefreshCw } from "lucide-react";
import { api, inTauri, type ClaudeUsageState } from "../api";
import { useEffect, useState } from "react";
import { tokens } from "../format";
import type { PlanAccountUsage, PlanWindow } from "../types";
import { Card, Empty, ProviderGlyph } from "./common";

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
  const today = new Date();
  const sameDay = d.toDateString() === today.toDateString();
  return sameDay
    ? d.toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })
    : d.toLocaleString("he-IL", { weekday: "short", day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" });
}

export function accountTitle(a: PlanAccountUsage): string {
  if (a.account_label) return a.account_label;
  if (a.account_id) return `חשבון ${a.account_id.slice(0, 8)}…`;
  return "מנוי שעוד לא זוהה";
}

function WindowRow({ w, now, tool }: { w: PlanWindow; now: number; tool: string }) {
  const label = windowLabel(w.window);
  const pct = w.used_percentage;
  const tone = pct == null ? "" : pct >= 90 ? "#e11d48" : pct >= 70 ? "#f59e0b" : "#14b8a6";
  return (
    <div className="plan-window" data-testid={`plan-${w.window}`}>
      <div className="plan-line">
        <strong>{label}</strong>
        <div className="progress"><div style={{ width: `${Math.min(100, pct ?? 0)}%`, background: tone || undefined }} /></div>
        <span className="plan-pct">
          {pct == null ? <span className="badge">לא ידוע</span> : <><strong className="ltr">{Math.round(pct)}%</strong> נוצל · נותרו <span className="ltr">{Math.round(w.remaining_percentage ?? 0)}%</span></>}
        </span>
      </div>
      <div className="hint" style={{ margin: 0 }}>
        {w.resets_at
          ? w.reset_since_report
            ? <>התאפס ב־{when(w.resets_at)} · ממתין לנתון חדש מ־{tool}</>
            : <>מתאפס ב־{when(w.resets_at)} ({untilText(w.resets_at, now)})</>
          : "מועד האיפוס לא ידוע"}
        {w.used_usd != null && w.limit_usd != null && <> · <span className="ltr">${w.used_usd} / ${w.limit_usd}</span></>}
        {w.tokens_in_window != null && (
          <span title="מה שהאפליקציה ספרה בחלון הזה; לא גודל המכסה"> · <span className="ltr">{tokens(w.tokens_in_window)}</span> טוקנים ב־{w.requests_in_window} בקשות{w.requests_without_tokens ? ` (${w.requests_without_tokens} בלי ספירה)` : ""}</span>
        )}
      </div>
    </div>
  );
}

const USAGE_TEXT: Record<ClaudeUsageState["state"], string> = {
  never: "הבדיקה הבאה תרוץ בתוך כחצי דקה מהפעלת התוכנה. עד אז מוצג הנתון האחרון שנשמר.",
  busy: "בודק עכשיו…",
  ok: "מעודכן",
  login_needed: "צריך להתחבר ל־Claude Code במחשב הזה: פתח טרמינל, הרץ claude auth login והתחבר עם חשבון המנוי.",
  not_found: "Claude Code לא נמצא במחשב הזה, ולכן אין אחוז לפי מודל.",
  no_report: "גרסת Claude Code או סוג המנוי לא מדווחים אחוז לפי מודל.",
  charged: "הבדיקה נעצרה: הפקודה הגיעה למודל וצרכה מהמכסה. היא לא תרוץ שוב לבד.",
  error: "הבדיקה נכשלה",
};

/** Weekly percent per model: comes from Claude Code's own /usage command (no model call). */
export function ModelUsageLine() {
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
  const bad = u.state === "charged" || u.state === "error" || u.state === "login_needed";
  const at = u.at && u.state === "ok" ? ` (${new Date(u.at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })})` : "";
  return (
    <div className="row space model-usage" data-testid="model-usage" style={{ marginTop: 6, gap: 8 }}>
      <span className={bad ? "err" : "hint"} style={{ margin: 0, flex: 1 }}>
        <strong>לפי מודל (Claude):</strong> {busy ? USAGE_TEXT.busy : USAGE_TEXT[u.state]}{at}{u.state === "error" && u.detail ? `: ${u.detail}` : ""}
      </span>
      <label className="row hint" style={{ gap: 4, margin: 0 }} title="בדיקה כל 10 דקות דרך הפקודה /usage של Claude Code. הבדיקה לא שולחת שאלה למודל ולא צורכת טוקנים.">
        <input type="checkbox" checked={u.auto ?? true} onChange={(e) => { const on = e.target.checked; api.setClaudeUsageAuto(on).then(() => setU({ ...u, auto: on })).catch(() => {}); }} /> אוטומטי
      </label>
      <button className="btn outline" style={{ padding: "3px 10px" }} disabled={busy} onClick={refresh}><RefreshCw size={14} /> {u.state === "charged" ? "נסה שוב" : "רענן"}</button>
    </div>
  );
}

export function PlanUsage({ plans, provider }: { plans: PlanAccountUsage[]; provider: string | null }) {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const id = setInterval(() => setNow(Date.now()), 30_000);
    return () => clearInterval(id);
  }, []);
  const list = plans.filter((p) => !provider || p.provider === provider);
  return (
    <Card className="side-card" title={<span title={'האחוזים ומועדי האיפוס מגיעים מ־Claude Code ומ־Codex עצמם. הספקים לא מפרסמים את גודל המכסה בטוקנים, ולכן "נספרו כאן" הוא מה שהאפליקציה ראתה בחלון, לא המכסה עצמה.'} style={{ display: "inline-flex", alignItems: "center", gap: 8 }}><Gauge size={18} /> מנויים ומכסות {list.length > 1 && <small>({list.length} מנויים)</small>}</span>}
      extra={inTauri ? <button className="btn outline" style={{ padding: "3px 10px" }} onClick={() => api.openMiniWindow().catch(() => {})} title="חלון קטן שנשאר מעל כל החלונות"><PictureInPicture2 size={14} /> חלון קטן</button> : undefined}>
      {inTauri && (!provider || provider === "anthropic") && <ModelUsageLine />}
      {list.length === 0 ? (
        <Empty>
          עדיין לא התקבל נתון מכסה. Claude Code מדווח כמה נוצל מהמנוי ומתי הוא מתאפס רק למנויי Pro/Max/Ultra, ורק אחרי הבקשה הראשונה בכל שיחה.
          ודא שהפעלת "ניטור בזמן אמת" (כולל שורת הסטטוס). מכסת Codex מופיעה לבד אחרי הבקשה הראשונה ב־Codex. ל־Gemini ול־Grok עדיין אין מקור למכסת מנוי, ולכן היא לא מוצגת.
        </Empty>
      ) : (
        <div className="plans">
          {list.map((a) => (
            <div key={`${a.provider}:${a.account_id ?? "?"}`} className="plan-account" data-testid="plan-account">
              <div className="plan-head" title={`הערכים נמסרו על ידי ${TOOL[a.provider] ?? a.provider} מתוך המנוי שלך; אינם הערכה של האפליקציה`}>
                <span className="row" style={{ gap: 6 }}><ProviderGlyph p={a.provider} /> <strong className={a.account_label ? "ltr" : ""}>{accountTitle(a)}</strong>{a.source === "demo" && <span className="pill">הדגמה</span>}</span>
                <span className="hint plan-sessions"><MessageSquare size={13} /> {a.sessions} שיחות{a.last_session_name ? <> · אחרונה: <strong>{a.last_session_name}</strong></> : null}</span>
              </div>
              {a.windows.map((w) => <WindowRow key={w.window} w={w} now={now} tool={TOOL[a.provider] ?? a.provider} />)}
            </div>
          ))}

        </div>
      )}
    </Card>
  );
}
