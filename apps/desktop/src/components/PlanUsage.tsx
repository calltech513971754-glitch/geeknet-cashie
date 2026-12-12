import { Gauge, MessageSquare, PictureInPicture2 } from "lucide-react";
import { api, inTauri } from "../api";
import { useEffect, useState } from "react";
import { tokens } from "../format";
import type { PlanAccountUsage, PlanWindow } from "../types";
import { Card, Empty, ProviderGlyph } from "./common";

const WINDOW_LABEL: Record<string, string> = {
  five_hour: "חלון 5 שעות",
  seven_day: "שבועי (7 ימים)",
  spend_limit: "מגבלת הוצאה",
};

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

function WindowRow({ w, now }: { w: PlanWindow; now: number }) {
  const label = WINDOW_LABEL[w.window] ?? w.window;
  const pct = w.used_percentage;
  const tone = pct == null ? "" : pct >= 90 ? "#e11d48" : pct >= 70 ? "#f59e0b" : "#14b8a6";
  return (
    <div className="plan-window" data-testid={`plan-${w.window}`}>
      <div className="row space">
        <strong>{label}</strong>
        <span>
          {pct == null ? <span className="badge">לא ידוע</span> : <><strong className="ltr">{Math.round(pct)}%</strong> נוצל · נותרו <strong className="ltr">{Math.round(w.remaining_percentage ?? 0)}%</strong></>}
        </span>
      </div>
      <div className="progress" style={{ margin: "6px 0" }}>
        <div style={{ width: `${Math.min(100, pct ?? 0)}%`, background: tone || undefined }} />
      </div>
      <div className="hint" style={{ margin: 0 }}>
        {w.resets_at
          ? w.reset_since_report
            ? <>התאפס ב־{when(w.resets_at)} · ממתין לנתון חדש מ־Claude Code</>
            : <>מתאפס ב־{when(w.resets_at)} ({untilText(w.resets_at, now)})</>
          : "מועד האיפוס לא ידוע"}
        {w.used_usd != null && w.limit_usd != null && <> · <span className="ltr">${w.used_usd} / ${w.limit_usd}</span></>}
        {w.tokens_in_window != null && (
          <> · נספרו כאן <span className="ltr">{tokens(w.tokens_in_window)}</span> טוקנים ב־{w.requests_in_window} בקשות{w.requests_without_tokens ? ` (${w.requests_without_tokens} בלי ספירה)` : ""}</>
        )}
      </div>
      {w.by_model && w.by_model.length > 0 && (
        <table className="plan-models" data-testid={`plan-models-${w.window}`}>
          <tbody>
            {w.by_model.map((m) => (
              <tr key={m.model ?? "?"}>
                <td className={m.model ? "ltr" : ""}>{m.model ?? "מודל לא ידוע"}</td>
                <td className="ltr">{tokens(m.tokens)}</td>
                <td className="ltr">{m.share_percentage == null ? "—" : `${Math.round(m.share_percentage)}%`}</td>
                <td>{m.requests} בקשות{m.requests_without_tokens ? ` (${m.requests_without_tokens} בלי ספירה)` : ""}</td>
              </tr>
            ))}
          </tbody>
        </table>
      )}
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
    <Card title={<><Gauge size={18} /> מנויים ומכסות {list.length > 1 && <small>({list.length} מנויים)</small>}</>}
      extra={inTauri ? <button className="btn outline" style={{ padding: "3px 10px" }} onClick={() => api.openMiniWindow().catch(() => {})} title="חלון קטן שנשאר מעל כל החלונות"><PictureInPicture2 size={14} /> חלון קטן</button> : undefined}>
      {list.length === 0 ? (
        <Empty>
          עדיין לא התקבל נתון מכסה. Claude Code מדווח כמה נוצל מהמנוי ומתי הוא מתאפס רק למנויי Pro/Max/Ultra, ורק אחרי הבקשה הראשונה בכל שיחה.
          ודא שהפעלת "ניטור בזמן אמת" (כולל שורת הסטטוס). ל־ChatGPT/Codex, Gemini ו־Grok אין מקור רשמי למכסת מנוי, ולכן היא לא מוצגת.
        </Empty>
      ) : (
        <div className="plans">
          {list.map((a) => (
            <div key={`${a.provider}:${a.account_id ?? "?"}`} className="plan-account" data-testid="plan-account">
              <div className="row space" style={{ marginBottom: 6 }}>
                <span className="row" style={{ gap: 6 }}><ProviderGlyph p={a.provider} /> <strong className={a.account_label ? "ltr" : ""}>{accountTitle(a)}</strong></span>
                <span className="pill" title="הערכים נמסרו על ידי Claude Code מתוך המנוי שלך; אינם הערכה של האפליקציה">מדווח{a.source === "demo" ? " · הדגמה" : ""}</span>
              </div>
              {a.windows.map((w) => <WindowRow key={w.window} w={w} now={now} />)}
              <div className="hint" style={{ marginTop: 4 }}>
                <MessageSquare size={13} /> {a.sessions} שיחות{a.last_session_name ? <> · אחרונה: <strong>{a.last_session_name}</strong></> : null}
              </div>
            </div>
          ))}
          <p className="hint">האחוזים ומועדי האיפוס מגיעים מ־Claude Code. Anthropic לא מפרסמת את גודל המכסה בטוקנים, ולכן "נספרו כאן" הוא מה שהאפליקציה ראתה בחלון, לא המכסה עצמה. גם הפירוק לפי מודל הוא ספירה שלנו: המנוי מדווח אחוז אחד לכל החלון, לא לכל מודל.</p>
        </div>
      )}
    </Card>
  );
}
