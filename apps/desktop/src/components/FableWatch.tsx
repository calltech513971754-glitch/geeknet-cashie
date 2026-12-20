// Warns (on screen and with a sound) while a conversation on Claude Fable is active, says which
// subscription and which conversation it is, and offers pause / stop / new session / clear old /
// hand off to another agent for it (where the app can control it). Activity = a request on a Fable
// model within the last 10 minutes, as counted by the app; nothing is guessed.
import { AlertTriangle, Volume2, VolumeX } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, onDataChanged } from "../api";
import { cleanName, time, tokens } from "../format";
import type { RequestRow } from "../types";
import { SessionControl } from "./SessionControl";

export const ACTIVE_MS = 10 * 60_000;
const SOUND_KEY = "fable_sound";
const ALERTED_KEY = "fable_alerted";

export const isFable = (r: Pick<RequestRow, "model_reported" | "model_requested" | "model_displayed">) =>
  /fable/i.test(r.model_reported ?? r.model_requested ?? r.model_displayed ?? "");

export type FableSession = { session_id: string; title: string | null; account: string | null; channel: string | null; provider: string | null; last: string; tokens: number | null; row: RequestRow };

/** Group recent Fable requests by conversation, newest first. */
export function activeFable(rows: RequestRow[], now: number): FableSession[] {
  const out = new Map<string, FableSession>();
  for (const r of rows) {
    if (!isFable(r) || !r.session_id || now - Date.parse(r.last_seen_at) > ACTIVE_MS) continue;
    const t = r.usage.input_total != null && r.usage.output_total != null ? r.usage.input_total + r.usage.output_total : null;
    const s = out.get(r.session_id);
    if (!s) {
      out.set(r.session_id, { session_id: r.session_id, title: r.session_name ?? null, account: r.account_label ?? r.account_id ?? null, channel: r.channel, provider: r.provider, last: r.last_seen_at, tokens: t, row: r });
    } else {
      s.tokens = s.tokens != null && t != null ? s.tokens + t : s.tokens ?? t;
      if (r.last_seen_at > s.last) { s.last = r.last_seen_at; s.row = r; }
      s.title ??= r.session_name ?? null;
      s.account ??= r.account_label ?? r.account_id;
    }
  }
  return [...out.values()].sort((a, b) => b.last.localeCompare(a.last));
}

function chime() {
  try {
    const Ctx = window.AudioContext ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
    if (!Ctx) return;
    const ctx = new Ctx();
    [880, 660, 880].forEach((f, i) => {
      const o = ctx.createOscillator(); const g = ctx.createGain();
      o.frequency.value = f; o.connect(g); g.connect(ctx.destination);
      const t0 = ctx.currentTime + i * 0.22;
      g.gain.setValueAtTime(0.0001, t0); g.gain.exponentialRampToValueAtTime(0.3, t0 + 0.02); g.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.2);
      o.start(t0); o.stop(t0 + 0.21);
    });
    setTimeout(() => ctx.close().catch(() => {}), 1200);
  } catch { /* no audio device */ }
  try {
    const sp = window.speechSynthesis;
    if (!sp) return;
    const he = sp.getVoices().find((v) => v.lang?.toLowerCase().startsWith("he"));
    const u = new SpeechSynthesisUtterance(he ? "שימו לב, שיחת פאבל פעילה" : "Attention: a Fable conversation is active");
    if (he) u.voice = he;
    setTimeout(() => sp.speak(u), 700);
  } catch { /* no speech */ }
}

/** Sound once per conversation, shared by the main window and the mini panel. */
function alertOnce(ids: string[]) {
  if (localStorage.getItem(SOUND_KEY) === "off") return;
  let seen: string[] = [];
  try { seen = JSON.parse(localStorage.getItem(ALERTED_KEY) ?? "[]"); } catch { seen = []; }
  const fresh = ids.filter((id) => !seen.includes(id));
  if (fresh.length === 0) return;
  localStorage.setItem(ALERTED_KEY, JSON.stringify([...seen, ...fresh].slice(-200)));
  chime();
}

export function FableWatch({ compact }: { compact?: boolean }) {
  const [list, setList] = useState<FableSession[]>([]);
  const [sound, setSound] = useState(localStorage.getItem(SOUND_KEY) !== "off");
  const load = useCallback(async () => {
    const rows = await api.listRequests({ provider: "anthropic", limit: 300 });
    const act = activeFable(rows, Date.now());
    setList(act);
    alertOnce(act.map((a) => a.session_id));
  }, []);
  useEffect(() => {
    load().catch(() => {});
    let un: (() => void) | undefined;
    onDataChanged(() => { load().catch(() => {}); }).then((u) => { un = u; });
    const iv = setInterval(() => { load().catch(() => {}); }, 30_000);
    return () => { un?.(); clearInterval(iv); };
  }, [load]);
  if (list.length === 0) return null;
  const toggle = () => { const on = !sound; localStorage.setItem(SOUND_KEY, on ? "on" : "off"); setSound(on); };
  return (
    <div className={`fable-watch ${compact ? "compact" : ""}`} role="alert" data-testid="fable-watch">
      <div className="fable-head">
        <AlertTriangle size={16} />
        <strong>{list.length === 1 ? "שים לב: שיחת Fable פעילה" : `שים לב: ${list.length} שיחות Fable פעילות`}</strong>
        <span className="hint">· מודל יקר, כל הודעה צורכת הרבה</span>
        <span style={{ flex: 1 }} />
        <button className="icon-btn" onClick={toggle} title={sound ? "השתק התראה קולית" : "הפעל התראה קולית"} aria-label={sound ? "השתק התראה קולית" : "הפעל התראה קולית"}>{sound ? <Volume2 size={15} /> : <VolumeX size={15} />}</button>
      </div>
      {list.map((s) => (
        <div key={s.session_id} className="fable-session">
          <div className="fable-meta">
            <span><span className="muted">מנוי:</span> <strong className="ltr">{s.account ?? "לא ידוע"}</strong></span>
            <span><span className="muted">שיחה:</span> <strong>{cleanName(s.title) ?? `#${s.session_id.slice(0, 8)}`}</strong></span>
            <span className="hint">אחרונה {time(s.last)} · {tokens(s.tokens)} טוקנים ב־10 דק'</span>
          </div>
          <SessionControl r={s.row} compact onChange={() => { load().catch(() => {}); }} />
        </div>
      ))}
    </div>
  );
}
