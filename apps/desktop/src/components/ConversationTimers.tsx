// Automatic timer per AI conversation (hour bank). Each conversation gets its own timer the moment
// the app first sees it, so measuring never waits for the owner. A client project can be assigned
// right away (pop-up) or after the conversation ended. Several conversations run at once: each row
// is its own measurement. An ended + assigned timer becomes a draft time entry (approval as usual).
import { Check, Maximize2, Square, Timer, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, onDataChanged } from "../api";
import { biz, type BizOverview, type ConvTimer, type ConvTimers } from "../bizApi";
import { providerName } from "../i18n";

const err = (e: unknown) => "שגיאה: " + String(e).replace(/^Error:\s*/, "");

export function clock(secs: number): string {
  const s = Math.max(0, Math.floor(secs));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h}:${String(m).padStart(2, "0")}:${String(s % 60).padStart(2, "0")}`;
}

/** Seconds measured so far: running timers count on locally between refreshes. */
export function liveSeconds(t: ConvTimer, nowMs: number): number {
  if (t.state !== "running") return t.seconds;
  const start = Date.parse(t.started_at);
  return Number.isNaN(start) ? t.seconds : Math.max(t.seconds, (nowMs - start) / 1000);
}

const toolLabel = (t: ConvTimer) => {
  const tool = t.tool === "claude_code" ? "Claude Code" : t.tool;
  return tool || (providerName as Record<string, string>)[t.provider] || t.provider || "AI";
};

const stateHe: Record<ConvTimer["state"], string> = { running: "רץ", ended: "ממתין לשיוך", recorded: "נרשם כטיוטה", dismissed: "לא לחיוב" };

function Row({ t, ov, now, say, reload }: { t: ConvTimer; ov: BizOverview | null; now: number; say: (m: string) => void; reload: () => void }) {
  const [client, setClient] = useState<number | null>(t.client_id);
  const [project, setProject] = useState<number | null>(t.project_id);
  const projects = (ov?.projects ?? []).filter((p) => !p.archived && (client == null || p.client_id === client));
  const open = t.state === "running" || t.state === "ended";
  const act = async (fn: () => Promise<unknown>, ok: string) => { try { await fn(); say(ok); reload(); } catch (e) { say(err(e)); } };
  return (
    <div className="ct-row" data-testid="conv-timer" data-state={t.state}>
      <div className="ct-head">
        <span className="ct-title" title={t.title ?? t.session_id}>{t.title ?? `${toolLabel(t)} · ${t.folder ?? "שיחה חדשה"}`}</span>
        <strong className="ct-clock ltr">{clock(liveSeconds(t, now))}</strong>
        <span className={`badge ${t.state === "running" ? "ok" : t.state === "ended" ? "warn" : ""}`}>{stateHe[t.state]}</span>
      </div>
      <div className="hint ct-meta">{toolLabel(t)}{t.folder ? ` · ${t.folder}` : ""} · התחיל {new Date(t.started_at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })}
        {t.project_name ? ` · ${t.client_name ?? ""} / ${t.project_name}` : ""}</div>
      {open && (
        <div className="ct-actions">
          <div className="ct-pick">
          <select aria-label="לקוח" value={client ?? ""} onChange={(e) => { setClient(e.target.value ? Number(e.target.value) : null); setProject(null); }}>
            <option value="">לקוח…</option>
            {ov?.clients.filter((c) => !c.archived).map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
          </select>
          <select aria-label="פרויקט" value={project ?? ""} onChange={(e) => {
            const id = e.target.value ? Number(e.target.value) : null;
            setProject(id);
            if (id != null) setClient(ov?.projects.find((p) => p.id === id)?.client_id ?? client);
          }}>
            <option value="">פרויקט…</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{client == null ? `${p.client_name} / ` : ""}{p.name}</option>)}
          </select>
          </div>
          <div className="ct-buttons">
          <button className="btn primary" disabled={project == null || project === t.project_id} onClick={() => act(() => biz.convTimerAction("assign", t.id, project),
            t.state === "running" ? "שויך. המדידה ממשיכה." : "שויך ונרשם כטיוטה בשעות (ממתין לאישור).")}><Check size={14} /> שייך</button>
          {t.state === "running" && <button className="btn" title="השיחה הסתיימה: עצור את המדידה עכשיו" onClick={() => act(() => biz.convTimerAction("stop", t.id), "המדידה נעצרה")}><Square size={14} /> סיים</button>}
          <button className="btn" title="לא עבודה ללקוח: סגור בלי רישום שעות" onClick={() => act(() => biz.convTimerAction("dismiss", t.id), "נסגר בלי רישום שעות")}><X size={14} /> לא לחיוב</button>
          </div>
        </div>
      )}
    </div>
  );
}

export function ConversationTimers({ compact = false }: { compact?: boolean }) {
  const [data, setData] = useState<ConvTimers | null>(null);
  const [ov, setOv] = useState<BizOverview | null>(null);
  const [now, setNow] = useState(Date.now());
  const [msg, setMsg] = useState<string | null>(null);
  const [cfg, setCfg] = useState<{ enabled: boolean; popup: boolean; idle: string } | null>(null);
  const load = useCallback(() => {
    biz.convTimers().then((d) => { setData(d); setNow(Date.now()); setCfg((c) => c ?? { enabled: d.enabled, popup: d.popup, idle: String(d.idle_min) }); }).catch((e) => setMsg(err(e)));
    biz.overview().then(setOv).catch(() => {});
  }, []);
  useEffect(() => {
    load();
    let un: (() => void) | undefined;
    onDataChanged(() => load()).then((u) => { un = u; });
    const refresh = window.setInterval(load, 10_000);
    const tick = window.setInterval(() => setNow(Date.now()), 1000);
    return () => { un?.(); window.clearInterval(refresh); window.clearInterval(tick); };
  }, [load]);
  const items = data?.items ?? [];
  const open = items.filter((t) => t.state === "running" || t.state === "ended");
  const done = compact ? [] : items.filter((t) => t.state === "recorded" || t.state === "dismissed").slice(0, 8);
  const running = open.filter((t) => t.state === "running").length;
  const saveCfg = async () => {
    if (!cfg) return;
    try { await biz.setConvTimerSettings(cfg.enabled, cfg.popup, Number(cfg.idle)); setMsg("ההגדרות נשמרו"); load(); } catch (e) { setMsg(err(e)); }
  };
  return (
    <div className="ct" data-testid="conv-timers">
      <div className="hint">
        {data && !data.enabled ? "הטיימרים האוטומטיים כבויים." : running
          ? `${running === 1 ? "שיחה אחת נמדדת" : `${running} שיחות נמדדות`} עכשיו. אפשר לשייך לפרויקט עכשיו או בסוף.`
          : "אין שיחה פעילה. הטיימר יתחיל לבד בשיחה הבאה."}
      </div>
      {msg && <div className="hint">{msg}</div>}
      {ov && ov.projects.filter((p) => !p.archived).length === 0 && open.length > 0 && (
        <div className="ct-note" data-testid="no-projects">
          <span>אין עדיין לקוחות ופרויקטים. הזמן נשמר, ואפשר לשייך אחר כך.</span>
          {compact && <button className="btn" onClick={() => api.focusMainWindow().catch(() => {})}>הוסף לקוח</button>}
        </div>
      )}
      {open.map((t) => <Row key={t.id} t={t} ov={ov} now={now} say={setMsg} reload={load} />)}
      {done.length > 0 && <div className="ct-done"><div className="hint">נסגרו לאחרונה</div>{done.map((t) => <Row key={t.id} t={t} ov={ov} now={now} say={setMsg} reload={load} />)}</div>}
      {!compact && cfg && (
        <div className="mini-form ct-cfg">
          <label><input type="checkbox" checked={cfg.enabled} onChange={(e) => setCfg({ ...cfg, enabled: e.target.checked })} /> טיימר אוטומטי לכל שיחה</label>
          <label><input type="checkbox" checked={cfg.popup} onChange={(e) => setCfg({ ...cfg, popup: e.target.checked })} /> חלון קופץ בתחילת שיחה</label>
          <label>סיום אחרי <input aria-label="דקות בלי פעילות" className="ltr" style={{ width: 50 }} value={cfg.idle} onChange={(e) => setCfg({ ...cfg, idle: e.target.value })} /> דקות בלי פעילות</label>
          <button className="btn" onClick={saveCfg}>שמור</button>
        </div>
      )}
    </div>
  );
}

/** Always-on-top pop-up (`#timers`), opened by the app when a conversation starts or ends unassigned. */
export function TimersPopup() {
  return (
    <div className="mini tp" dir="rtl" data-testid="timers-popup">
      <div className="tp-head">
        <strong className="tp-title"><Timer size={16} /> טיימר שיחה</strong>
        <span className="tp-tools">
          <button className="icon-btn sm" title="פתח את האפליקציה" aria-label="פתח את האפליקציה" onClick={() => api.focusMainWindow().catch(() => {})}><Maximize2 size={14} /></button>
          <button className="icon-btn sm" title="הסתר (המדידה ממשיכה)" aria-label="הסתר" onClick={() => biz.hideTimersWindow().catch(() => {})}><X size={14} /></button>
        </span>
      </div>
      <ConversationTimers compact />
    </div>
  );
}
