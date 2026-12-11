// Loop guard: when a managed agent shows loop evidence (same request repeated, retry storm, or a
// token burn above the threshold) a popup appears with a siren and a countdown. When the countdown
// ends with no answer the agent is stopped automatically. "It's fine" lets it continue.
import { Siren, Square } from "lucide-react";
import { useCallback, useContext, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { LangCtx } from "../i18n";

export type LoopSettings = {
  enabled: boolean;
  /** siren length in seconds (default 5) */
  sirenSecs: number;
  /** seconds until automatic stop; 0 = never stop automatically */
  autoStopSecs: number;
  /** Do Not Disturb: popup still appears, no siren */
  dnd: boolean;
  /** tokens in 5 minutes that count as "burning"; 0 disables that rule */
  burnTokens: number;
  /** after "It's fine", do not alert again for this agent for N minutes */
  snoozeMins: number;
};

export const defaultLoopSettings: LoopSettings = { enabled: true, sirenSecs: 5, autoStopSecs: 60, dnd: false, burnTokens: 1_000_000, snoozeMins: 15 };
const KEY = "loopGuard";

const clamp = (v: unknown, lo: number, hi: number, d: number) => {
  const n = Number(v);
  return Number.isFinite(n) ? Math.min(hi, Math.max(lo, Math.round(n))) : d;
};

export function loadLoopSettings(): LoopSettings {
  try {
    const raw = JSON.parse(localStorage.getItem(KEY) ?? "{}") as Partial<LoopSettings>;
    const d = defaultLoopSettings;
    return {
      enabled: raw.enabled ?? d.enabled,
      sirenSecs: clamp(raw.sirenSecs, 0, 60, d.sirenSecs),
      autoStopSecs: clamp(raw.autoStopSecs, 0, 3600, d.autoStopSecs),
      dnd: raw.dnd ?? d.dnd,
      burnTokens: clamp(raw.burnTokens, 0, 1_000_000_000, d.burnTokens),
      snoozeMins: clamp(raw.snoozeMins, 1, 24 * 60, d.snoozeMins),
    };
  } catch {
    return { ...defaultLoopSettings };
  }
}

export function saveLoopSettings(s: LoopSettings) {
  localStorage.setItem(KEY, JSON.stringify(s));
  window.dispatchEvent(new Event("loop-settings-changed"));
}

export type LoopHit = { run_id: string; label: string; provider: string | null; project: string | null; signals: { rule: string; evidence_he: string; evidence_en: string }[] };

/** Synthesised siren (no audio file): a tone sweeping up and down, for `secs` seconds. */
export function playSiren(secs: number): () => void {
  if (secs <= 0) return () => {};
  const AC = (window as unknown as { AudioContext?: typeof AudioContext; webkitAudioContext?: typeof AudioContext }).AudioContext
    ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AC) return () => {};
  try {
    const ctx = new AC();
    const osc = ctx.createOscillator();
    const gain = ctx.createGain();
    osc.type = "sawtooth";
    const t0 = ctx.currentTime;
    for (let t = 0; t < secs; t += 1) {
      osc.frequency.setValueAtTime(650, t0 + t);
      osc.frequency.linearRampToValueAtTime(1250, t0 + t + 0.5);
      osc.frequency.linearRampToValueAtTime(650, t0 + t + 1);
    }
    gain.gain.setValueAtTime(0.18, t0);
    gain.gain.setValueAtTime(0, t0 + secs);
    osc.connect(gain).connect(ctx.destination);
    osc.start();
    osc.stop(t0 + secs);
    const close = () => { try { osc.stop(); } catch { /* already stopped */ } ctx.close().catch(() => {}); };
    osc.onended = close;
    return close;
  } catch {
    return () => {};
  }
}

const txt = {
  he: {
    title: "נראה שסוכן נתקע בלולאה ושורף טוקנים",
    auto: (n: number) => `הסוכן ייעצר אוטומטית בעוד ${n} שניות`,
    noAuto: "עצירה אוטומטית כבויה בהגדרות",
    stopNow: "עצור מייד",
    ok: "זה בסדר, שימשיך",
    mute: "השתק סירנה",
    stopped: "הסוכן נעצר",
    note: "העצירה מקומית: בקשה שכבר נשלחה לספק עשויה להיות מחויבת.",
  },
  en: {
    title: "An agent looks stuck in a loop and is burning tokens",
    auto: (n: number) => `The agent will be stopped automatically in ${n} s`,
    noAuto: "Automatic stop is off in settings",
    stopNow: "Stop now",
    ok: "It's fine, let it continue",
    mute: "Mute siren",
    stopped: "Agent stopped",
    note: "Local stop: a request already sent to the provider may still be billed.",
  },
};

export function LoopGuard({ pollMs = 10000 }: { pollMs?: number }) {
  const lang = useContext(LangCtx);
  const L = lang === "he" ? txt.he : txt.en;
  const [settings, setSettings] = useState<LoopSettings>(loadLoopSettings);
  const [hit, setHit] = useState<LoopHit | null>(null);
  const [left, setLeft] = useState<number>(0);
  const snoozed = useRef<Record<string, number>>({});
  const stopSiren = useRef<() => void>(() => {});
  const busy = useRef(false);

  useEffect(() => {
    const f = () => setSettings(loadLoopSettings());
    window.addEventListener("loop-settings-changed", f);
    return () => window.removeEventListener("loop-settings-changed", f);
  }, []);

  // poll for loop evidence on running managed agents
  useEffect(() => {
    if (!settings.enabled) return;
    let alive = true;
    const tick = async () => {
      if (hit) return;
      try {
        const hits = await api.loopCheck(settings.burnTokens);
        const now = Date.now();
        const next = hits.find((h) => (snoozed.current[h.run_id] ?? 0) < now);
        if (alive && next) setHit(next);
      } catch { /* backend not ready; try again next tick */ }
    };
    tick();
    const iv = window.setInterval(tick, pollMs);
    return () => { alive = false; window.clearInterval(iv); };
  }, [settings.enabled, settings.burnTokens, pollMs, hit]);

  // new alert: bring window to front, siren (unless DND), start countdown
  useEffect(() => {
    if (!hit) return;
    api.focusMainWindow().catch(() => {});
    stopSiren.current = settings.dnd ? () => {} : playSiren(settings.sirenSecs);
    setLeft(settings.autoStopSecs);
    return () => stopSiren.current();
  }, [hit]); // eslint-disable-line react-hooks/exhaustive-deps

  const stop = useCallback(async (decision: "stop_now" | "auto_stop") => {
    if (!hit || busy.current) return;
    busy.current = true;
    stopSiren.current();
    try { await api.stopRunNow(hit.run_id); } catch { /* already gone */ }
    api.loopDecision(hit.run_id, decision).catch(() => {});
    busy.current = false;
    setHit(null);
  }, [hit]);

  const keepGoing = () => {
    if (!hit) return;
    stopSiren.current();
    snoozed.current[hit.run_id] = Date.now() + settings.snoozeMins * 60_000;
    api.loopDecision(hit.run_id, "continue").catch(() => {});
    setHit(null);
  };

  // countdown → automatic stop
  useEffect(() => {
    if (!hit || settings.autoStopSecs <= 0) return;
    if (left <= 0) { stop("auto_stop"); return; }
    const t = window.setTimeout(() => setLeft((n) => n - 1), 1000);
    return () => window.clearTimeout(t);
  }, [hit, left, settings.autoStopSecs, stop]);

  if (!hit) return null;
  return (
    <div className="drawer-bg loop-bg">
      <div className="card drawer loop-alert" role="alertdialog" aria-modal="true" aria-labelledby="loop-title">
        <h3 id="loop-title" className="row" style={{ gap: 8 }}><Siren size={22} className="siren-icon" /> {L.title}</h3>
        <p><strong>{hit.label}</strong>{hit.project ? ` · ${hit.project}` : ""}</p>
        <ul>{hit.signals.map((s) => <li key={s.rule}>{lang === "he" ? s.evidence_he : s.evidence_en}</li>)}</ul>
        <p className="loop-countdown" aria-live="polite">{settings.autoStopSecs > 0 ? L.auto(Math.max(0, left)) : L.noAuto}</p>
        <div className="row" style={{ gap: 8 }}>
          <button className="btn danger" onClick={() => stop("stop_now")}><Square size={15} /> {L.stopNow}</button>
          <button className="btn primary" onClick={keepGoing}>{L.ok}</button>
          {!settings.dnd && <button className="btn" onClick={() => stopSiren.current()}>{L.mute}</button>}
        </div>
        <p className="hint">{L.note}</p>
      </div>
    </div>
  );
}
