// Automatic timer per AI conversation (hour bank). Each conversation gets its own timer the moment
// the app first sees it, so measuring never waits for the owner. A client project can be assigned
// right away (pop-up) or after the conversation ended. Several conversations run at once: each row
// is its own measurement. An ended + assigned timer becomes a draft time entry (approval as usual).
import { cleanName } from "../format";
import { ArrowLeftRight, Check, ExternalLink, EyeOff, Maximize2, Pencil, Plus, Square, Timer, X } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, onDataChanged, type HandoffTarget } from "../api";
import { useConvMenu } from "./ConvMenu";
import { biz, type BizOverview, type ConvTimer, type ConvTimers } from "../bizApi";
import { providerName } from "../i18n";
import { FableAlarm, fableSirenOn, useActiveFable } from "./FableAlarm";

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

const stateHe: Record<ConvTimer["state"], string> = { running: "רץ", ended: "ממתין לשיוך", recorded: "נרשם כטיוטה", dismissed: "לא נרשם" };

/** "Anonymous": no client, no project. Keeps measuring, never asks again, no time entry. */
export const isAnon = (t: ConvTimer) => t.end_reason === "anonymous";
/** Still waiting for the owner's answer (what keeps the pop-up open). */
export const isPending = (t: ConvTimer) => (t.state === "running" || t.state === "ended") && t.project_id == null && !isAnon(t);
const stateLabel = (t: ConvTimer) => isAnon(t) ? (t.state === "running" ? "רץ · אנונימי" : "אנונימי") : stateHe[t.state];

const NEW = "__new";

/** Inline "new client" / "new project" form inside a timer row (no trip to the main window). */
function NewItem({ kind, clientName, say, onDone }: { kind: "client" | "project"; clientName?: string; say: (m: string) => void; onDone: (name: string, sub: string) => Promise<void> }) {
  const [name, setName] = useState("");
  const [sub, setSub] = useState(kind === "client" ? "client" : "retainer");
  const [busy, setBusy] = useState(false);
  const save = async () => {
    if (!name.trim() || busy) return;
    setBusy(true);
    try { await onDone(name.trim(), sub); } catch (e) { say(err(e)); setBusy(false); }
  };
  return (
    <div className="ct-new" data-testid={`ct-new-${kind}`}>
      <input autoFocus aria-label={kind === "client" ? "שם לקוח חדש" : "שם פרויקט חדש"} value={name}
        placeholder={kind === "client" ? "שם הלקוח החדש" : `פרויקט חדש${clientName ? ` ל${clientName}` : ""}`}
        onChange={(e) => setName(e.target.value)} onKeyDown={(e) => { if (e.key === "Enter") void save(); }} />
      {kind === "client"
        ? <select aria-label="סוג לקוח" value={sub} onChange={(e) => setSub(e.target.value)}><option value="client">לקוח</option><option value="internal">פנימי</option></select>
        : <select aria-label="סוג פרויקט" value={sub} onChange={(e) => setSub(e.target.value)}><option value="retainer">שעות / בנק</option><option value="adhoc">חד־פעמי</option><option value="internal">פנימי</option></select>}
      <button className="btn primary" disabled={!name.trim() || busy} onClick={() => void save()}><Plus size={14} /> צור</button>
    </div>
  );
}

/** Only Claude Code goes through the app's gate hook, so only it can be moved to another model. */
export const canSwitchModel = (t: Pick<ConvTimer, "provider" | "tool" | "state">) =>
  t.provider === "anthropic" && t.state === "running" && /claude[\s_]?code/i.test(t.tool ?? "");

const MODELS: { v: HandoffTarget; label: string }[] = [
  { v: "sonnet", label: "Sonnet (זול יותר)" },
  { v: "opus", label: "Opus" },
  { v: "codex", label: "Codex (מנוי OpenAI)" },
];

/** Switch model = summary note + new Claude Code (or Codex) window on the chosen model; the old
 *  conversation is closed by the gate. A running conversation's model can't be changed from outside. */
function ModelSwitch({ t, say }: { t: ConvTimer; say: (m: string) => void }) {
  const [to, setTo] = useState<HandoffTarget>("sonnet");
  const [busy, setBusy] = useState(false);
  const go = async () => {
    setBusy(true);
    try {
      const h = await api.sessionHandoff(t.session_id, true, to);
      const who = to === "codex" ? "Codex" : `Claude Code על ${to === "sonnet" ? "Sonnet" : "Opus"}`;
      if (!h.launched) { try { await navigator.clipboard.writeText(h.prompt); } catch { /* no clipboard */ } }
      say(h.launched ? `נפתח חלון ${who} שממשיך מהשיחה. השיחה הישנה נסגרה.` : `השיחה הישנה נסגרה, אבל חלון חדש לא נפתח${h.launch_error ? ` (${h.launch_error})` : ""}. ההנחיה הועתקה: הדבק אותה ב־${who}.`);
    } catch (e) { say(err(e)); }
    setBusy(false);
  };
  return (
    <div className="ct-model" data-testid="ct-model">
      <select aria-label="החלף מודל" value={to} disabled={busy} onChange={(e) => setTo(e.target.value as HandoffTarget)}>
        {MODELS.map((m) => <option key={m.v} value={m.v}>{m.label}</option>)}
      </select>
      <button className="btn" disabled={busy} onClick={() => void go()} title="שומר סיכום, סוגר את השיחה הזו ופותח חלון חדש על המודל שבחרת"><ArrowLeftRight size={14} /> החלף מודל</button>
    </div>
  );
}

function Row({ t, ov, now, say, reload, refreshOv, fable }: { t: ConvTimer; ov: BizOverview | null; now: number; say: (m: string) => void; reload: () => void | Promise<void>; refreshOv: () => Promise<void>; fable?: boolean }) {
  const [client, setClient] = useState<number | null>(t.client_id);
  const [project, setProject] = useState<number | null>(t.project_id);
  const [adding, setAdding] = useState<"client" | "project" | null>(null);
  const [renaming, setRenaming] = useState<string | null>(null);
  const clientName = ov?.clients.find((c) => c.id === client)?.name;
  const projects = (ov?.projects ?? []).filter((p) => !p.archived && (client == null || p.client_id === client));
  const open = t.state === "running" || t.state === "ended";
  const act = async (fn: () => Promise<unknown>, ok: string) => { try { await fn(); say(ok); await reload(); } catch (e) { say(err(e)); } };
  // choosing a project IS the assignment: no second "assign" press (the owner asked what it was for)
  const assign = (id: number) => act(() => biz.convTimerAction("assign", t.id, id), t.state === "running" ? "שויך לפרויקט. המדידה ממשיכה." : "שויך ונרשם כטיוטה בשעות (ממתין לאישור).");
  const shown = cleanName(t.title) ?? `${toolLabel(t)} · ${t.folder ?? "שיחה חדשה"}`;
  const saveName = async () => {
    const name = (renaming ?? "").trim();
    setRenaming(null);
    if (name === (cleanName(t.title) ?? "")) return;
    await act(() => api.renameSession(t.provider || null, t.session_id, name || null), name ? "שם השיחה עודכן" : "השם הידני הוסר");
  };
  const menu = useConvMenu();
  const jump = () => { (t.open_link ? biz.openConvTimerLink(t.id).then(() => true) : biz.openConversation(t.provider, t.session_id)).then((exact) => say(biz.openedText(exact))).catch((e) => say(err(e))); };
  return (
    <div className={`ct-row ${fable ? "ct-fable" : ""}`} data-testid="conv-timer" data-state={t.state}>
      {menu.node}
      <div className="ct-head">
        {renaming != null
          ? <input className="ct-rename" autoFocus aria-label="שם השיחה" value={renaming} maxLength={120} placeholder="שם או נושא השיחה"
              onChange={(e) => setRenaming(e.target.value)} onBlur={() => void saveName()}
              onKeyDown={(e) => { if (e.key === "Enter") void saveName(); if (e.key === "Escape") setRenaming(null); }} />
          : <span className="ct-title" title={`${cleanName(t.title) ?? t.session_id}${t.open_link ? "\nלחיצה כפולה או קליק ימני: פתח את השיחה המקורית" : ""}`}
              onDoubleClick={jump} onContextMenu={menu.onContextMenu(jump)}>{shown}</span>}
        {renaming == null && <button className="icon-btn sm" data-testid="ct-rename" title="שנה את שם השיחה" aria-label="שנה את שם השיחה" onClick={() => setRenaming(cleanName(t.title) ?? "")}><Pencil size={13} /></button>}
        {t.open_link && <button className="icon-btn sm ct-open" data-testid="ct-open" title="קפוץ לשיחה" aria-label="קפוץ לשיחה"
          onClick={() => biz.openConvTimerLink(t.id).then(() => say("השיחה נפתחת…")).catch((e) => say(err(e)))}><ExternalLink size={14} /></button>}
        <strong className="ct-clock ltr">{clock(liveSeconds(t, now))}</strong>
        {fable && <span className="badge bad">Fable</span>}
        <span className={`badge ${t.state === "running" ? "ok" : t.state === "ended" ? "warn" : ""}`}>{stateLabel(t)}</span>
      </div>
      <div className="hint ct-meta">{toolLabel(t)}{t.folder ? ` · ${t.folder}` : ""} · התחיל {new Date(t.started_at).toLocaleTimeString("he-IL", { hour: "2-digit", minute: "2-digit" })}
        {t.project_name ? ` · ${t.client_name ?? ""} / ${t.project_name}` : ""}</div>
      {open && (
        <div className="ct-actions">
          <div className="ct-pick">
          <select aria-label="לקוח" value={adding === "client" ? NEW : client ?? ""} onChange={(e) => {
            if (e.target.value === NEW) { setAdding("client"); return; }
            setAdding(null); setClient(e.target.value ? Number(e.target.value) : null); setProject(null);
          }}>
            <option value="">לקוח…</option>
            {ov?.clients.filter((c) => !c.archived).map((c) => <option key={c.id} value={c.id}>{c.name}</option>)}
            <option value={NEW}>+ לקוח חדש…</option>
          </select>
          <button className="icon-btn sm" data-testid="ct-add-client" title="לקוח חדש" aria-label="לקוח חדש" onClick={() => setAdding(adding === "client" ? null : "client")}><Plus size={14} /></button>
          <select aria-label="פרויקט" value={adding === "project" ? NEW : project ?? ""} onChange={(e) => {
            if (e.target.value === NEW) { setAdding("project"); return; }
            setAdding(null);
            const id = e.target.value ? Number(e.target.value) : null;
            setProject(id);
            if (id != null) {
              setClient(ov?.projects.find((p) => p.id === id)?.client_id ?? client);
              if (id !== t.project_id) void assign(id);
            }
          }}>
            <option value="">פרויקט…</option>
            {projects.map((p) => <option key={p.id} value={p.id}>{client == null ? `${p.client_name} / ` : ""}{p.name}</option>)}
            <option value={NEW} disabled={client == null}>{client == null ? "+ פרויקט חדש (בחר לקוח קודם)" : `+ פרויקט חדש ל${clientName ?? "לקוח"}…`}</option>
          </select>
          <button className="icon-btn sm" data-testid="ct-add-project" title={client == null ? "פרויקט חדש: בחר או צור לקוח קודם" : `פרויקט חדש ל${clientName ?? "לקוח"}`} aria-label="פרויקט חדש"
            onClick={() => client == null ? (setAdding("client"), say("קודם לקוח: בחר מהרשימה או צור חדש")) : setAdding(adding === "project" ? null : "project")}><Plus size={14} /></button>
          </div>
          {adding === "client" && <NewItem kind="client" say={say} onDone={async (name, kind) => {
            const id = await biz.addClient(name, kind);
            await refreshOv();
            setClient(id); setProject(null); setAdding("project");
            say(`הלקוח "${name}" נוסף. עכשיו תן שם לפרויקט.`);
          }} />}
          {adding === "project" && client != null && <NewItem key={client} kind="project" clientName={clientName} say={say} onDone={async (name, kind) => {
            const id = await biz.addProject(client, name, kind);
            await refreshOv();
            setProject(id); setAdding(null);
            await assign(id);
          }} />}
          <div className="ct-buttons">
          {!isAnon(t) && (
            <span className="ct-channel" role="radiogroup" aria-label="ערוץ מדידה">
              {[true, false].map((b) => {
                const on = (t.billable !== false) === b;
                return <button key={String(b)} className={`btn ${on ? "on" : ""}`} role="radio" aria-checked={on} data-testid={b ? "ct-billable" : "ct-unbilled"}
                  title={b ? "הזמן נמדד, נרשם בפרויקט ונכנס לחיוב אחרי אישור" : "הזמן נמדד ונרשם בפרויקט, ולא יורד מבנק השעות"}
                  onClick={() => { if (!on) void act(() => biz.convTimerAction(b ? "billable" : "not_billable", t.id), b ? "נמדד עם חיוב" : "נמדד בלי חיוב. הזמן עדיין נרשם בפרויקט."); }}>{on && <Check size={13} />} {b ? "עם חיוב" : "בלי חיוב"}</button>;
              })}
            </span>
          )}
          {!isAnon(t) && <button className="btn" data-testid="ct-anon" title="בלי לקוח ובלי פרויקט: המדידה נשמרת והחלון לא ישאל שוב" onClick={() => act(() => biz.convTimerAction("anonymous", t.id),
            "נשמר כאנונימי, בלי לקוח ופרויקט")}><EyeOff size={14} /> אנונימי</button>}
          {t.state === "running" && <button className="btn" title="השיחה הסתיימה: עצור את המדידה עכשיו" onClick={() => act(() => biz.convTimerAction("stop", t.id), "המדידה נעצרה")}><Square size={14} /> סיים</button>}
          </div>
          {canSwitchModel(t) && <ModelSwitch t={t} say={say} />}
        </div>
      )}
    </div>
  );
}

export function ConversationTimers({ compact = false, fableIds = [] }: { compact?: boolean; fableIds?: string[] }) {
  const [data, setData] = useState<ConvTimers | null>(null);
  const [ov, setOv] = useState<BizOverview | null>(null);
  const [now, setNow] = useState(Date.now());
  const [msg, setMsg] = useState<string | null>(null);
  const [cfg, setCfg] = useState<{ enabled: boolean; popup: boolean; idle: string } | null>(null);
  const load = useCallback(() => {
    biz.convTimers().then((d) => { setData(d); setNow(Date.now()); setCfg((c) => c ?? { enabled: d.enabled, popup: d.popup, idle: String(d.idle_min) }); }).catch((e) => setMsg(err(e)));
    biz.overview().then(setOv).catch(() => {});
  }, []);
  const refreshOv = useCallback(async () => { setOv(await biz.overview()); }, []);
  useEffect(() => {
    load();
    let un: (() => void) | undefined;
    onDataChanged(() => load()).then((u) => { un = u; });
    const refresh = window.setInterval(load, 10_000);
    const tick = window.setInterval(() => setNow(Date.now()), 1000);
    return () => { un?.(); window.clearInterval(refresh); window.clearInterval(tick); };
  }, [load]);
  // a result line is shown for a few seconds only (it must not greet the next pop-up)
  useEffect(() => { if (!msg) return; const h = window.setTimeout(() => setMsg(null), 6000); return () => window.clearTimeout(h); }, [msg]);
  const items = data?.items ?? [];
  // the pop-up shows only what still needs an answer or is assigned and running; anonymous ones stay quiet
  const open = items.filter((t) => (t.state === "running" || t.state === "ended") && !(compact && isAnon(t)));
  // after an answer in the pop-up: nothing left to ask → the pop-up goes away (measuring goes on)
  const afterAction = useCallback(async () => {
    try {
      const d = await biz.convTimers();
      setData(d); setNow(Date.now());
      if (compact && !d.items.some(isPending)) await biz.hideTimersWindow();
    } catch (e) { setMsg(err(e)); }
    biz.overview().then(setOv).catch(() => {});
  }, [compact]);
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
          <span>אין עדיין לקוחות ופרויקטים. אפשר ליצור אותם כאן מהרשימה ("+ לקוח חדש"), או לשייך אחר כך.</span>
          {compact && <button className="btn" onClick={() => api.focusMainWindow().catch(() => {})}>הוסף לקוח</button>}
        </div>
      )}
      {open.map((t) => <Row key={t.id} t={t} ov={ov} now={now} say={setMsg} reload={afterAction} refreshOv={refreshOv} fable={t.provider === "anthropic" && fableIds.includes(t.session_id)} />)}
      {done.length > 0 && <div className="ct-done"><div className="hint">נסגרו לאחרונה</div>{done.map((t) => <Row key={t.id} t={t} ov={ov} now={now} say={setMsg} reload={load} refreshOv={refreshOv} />)}</div>}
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
  const fable = useActiveFable(fableSirenOn());
  return (
    <div className="mini tp" dir="rtl" data-testid="timers-popup">
      <div className="tp-head">
        <strong className="tp-title"><Timer size={16} /> טיימר שיחה</strong>
        <span className="tp-tools">
          <button className="icon-btn sm" title="פתח את האפליקציה" aria-label="פתח את האפליקציה" onClick={() => api.focusMainWindow().catch(() => {})}><Maximize2 size={14} /></button>
          <button className="icon-btn sm" title="הסתר (המדידה ממשיכה)" aria-label="הסתר" onClick={() => biz.hideTimersWindow().catch(() => {})}><X size={14} /></button>
        </span>
      </div>
      <FableAlarm list={fable} />
      <ConversationTimers compact fableIds={fable.map((s) => s.session_id)} />
    </div>
  );
}
