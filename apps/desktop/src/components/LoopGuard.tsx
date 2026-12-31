// Loop guard popup. Detection, the 60-second deadline and the automatic stop all run in the
// background service (they keep working when this window is hidden or closed to the tray). This
// popup only shows the stored alert with its full context and sends the owner's decision; the
// backend decides atomically, so a click that races the deadline cannot both continue and stop.
import { Siren, Square } from "lucide-react";
import { useCallback, useContext, useEffect, useRef, useState } from "react";
import { api } from "../api";
import { biz, type GuardAlert } from "../bizApi";
import { LangCtx, useT, type Key } from "../i18n";
import { useDialog } from "./common";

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
/** Soft two-note reminder (about one second, quiet). Returns a function that stops it. */
export function playSoftChime(): () => void {
  const AC = (window as unknown as { AudioContext?: typeof AudioContext }).AudioContext
    ?? (window as unknown as { webkitAudioContext?: typeof AudioContext }).webkitAudioContext;
  if (!AC) return () => {};
  try {
    const ctx = new AC();
    [660, 880].forEach((f, i) => {
      const o = ctx.createOscillator(); const g = ctx.createGain();
      o.type = "sine"; o.frequency.value = f; o.connect(g); g.connect(ctx.destination);
      const t0 = ctx.currentTime + i * 0.28;
      g.gain.setValueAtTime(0.0001, t0); g.gain.exponentialRampToValueAtTime(0.08, t0 + 0.03); g.gain.exponentialRampToValueAtTime(0.0001, t0 + 0.6);
      o.start(t0); o.stop(t0 + 0.62);
    });
    const close = () => { ctx.close().catch(() => {}); };
    window.setTimeout(close, 1300);
    return close;
  } catch {
    return () => {};
  }
}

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

export function LoopGuard({ pollMs = 2000 }: { pollMs?: number }) {
  const t = useT();
  const lang = useContext(LangCtx);
  const [settings, setSettings] = useState<LoopSettings>(loadLoopSettings);
  const [alert, setAlert] = useState<GuardAlert | null>(null);
  const [left, setLeft] = useState(0);
  const [details, setDetails] = useState(false);
  const [result, setResult] = useState<string | null>(null);
  const stopSiren = useRef<() => void>(() => {});
  const shown = useRef<number | null>(null);

  useEffect(() => {
    const f = () => setSettings(loadLoopSettings());
    window.addEventListener("loop-settings-changed", f);
    return () => window.removeEventListener("loop-settings-changed", f);
  }, []);

  const poll = useCallback(async () => {
    try {
      const list = await biz.guardAlerts(true);
      const next = list.find((a) => a.state === "pending") ?? null;
      setAlert(next);
      if (next) setLeft(next.seconds_left);
    } catch { /* backend not ready; next tick */ }
  }, []);
  useEffect(() => {
    poll();
    const iv = window.setInterval(poll, pollMs);
    return () => window.clearInterval(iv);
  }, [poll, pollMs]);

  // a new alert: bring the window up, siren unless DND / quiet hours / sound off
  useEffect(() => {
    if (!alert || shown.current === alert.id) return;
    shown.current = alert.id;
    setDetails(false);
    setResult(null);
    api.focusMainWindow().catch(() => {});
    const silent = settings.dnd || alert.evidence.quiet || alert.evidence.sound === false;
    stopSiren.current = silent ? () => {} : playSiren(settings.sirenSecs);
  }, [alert, settings.dnd, settings.sirenSecs]);
  useEffect(() => () => stopSiren.current(), []);

  // local countdown between polls (display only; the deadline itself is stored in the backend)
  useEffect(() => {
    if (!alert || left <= 0) return;
    const t = window.setTimeout(() => setLeft((n) => n - 1), 1000);
    return () => window.clearTimeout(t);
  }, [alert, left]);

  const decide = async (d: "continue" | "stop_now") => {
    if (!alert) return;
    stopSiren.current();
    try {
      const state = await biz.guardDecide(alert.id, d);
      setResult(state === "continued" ? t("lg_continued") : state === "stop_requested" ? t("lg_stop_sent") : t("lg_handled", state));
    } catch (e) { setResult(String(e)); }
    setAlert(null);
    window.setTimeout(() => setResult(null), 6000);
  };

  // waits for a decision: Esc doesn't answer, and the focus stays on the window so that a key typed elsewhere doesn't either
  const box = useDialog(null);
  if (!alert) return result ? <div className="toast" role="status">{result}</div> : null;
  const ev = alert.evidence;
  const enforce = ev.expected_action !== "notify_only" && alert.mode !== "monitor";
  const tokens = ev.tokens_in_window == null ? t("unknown") : ev.tokens_in_window.toLocaleString("he-IL");
  return (
    <div className="drawer-bg loop-bg">
      <div ref={box} className="card drawer loop-alert" role="alertdialog" aria-modal="true" aria-labelledby="loop-title">
        <h3 id="loop-title" className="row" style={{ gap: 8 }}><Siren size={22} className="siren-icon" aria-hidden /> {t("lg_title")}</h3>
        <dl className="guard-ctx">
          <dt>{t("lg_agent")}</dt><dd>{ev.label ?? alert.run_id}{ev.tool ? ` · ${ev.tool}` : ""}</dd>
          <dt>{t("lg_sub")}</dt><dd>{ev.subscription_label ?? t("lg_no_sub")}{ev.account_email ? <> · <bdi className="ltr">{ev.account_email}</bdi></> : null}</dd>
          <dt>{t("lg_chat")}</dt><dd>{ev.conversation ?? t("unknown")}</dd>
          <dt>{t("lg_client")}</dt><dd>{[ev.client, ev.project, ev.work_item].filter(Boolean).join(" · ") || t("lg_no_sub")}</dd>
          <dt>{t("lg_models")}</dt><dd className="ltr">{ev.models?.length ? ev.models.join(", ") : t("unknown")}</dd>
          <dt>{t("lg_window")}</dt><dd>{t("lg_counts", ev.requests_in_window ?? "?", tokens)}{ev.cost_usd_in_window ? ` · $${ev.cost_usd_in_window}` : ""}</dd>
        </dl>
        <ul style={{ margin: "4px 0" }}>{(ev.signals ?? []).map((s) => <li key={s.rule}>{lang === "en" ? s.evidence_en : lang === "he" ? s.evidence_he : t(`lg_r_${s.rule}` as Key) ?? s.evidence_en}</li>)}</ul>
        <p className="loop-countdown">{enforce ? t("lg_stop_in", Math.max(0, left)) : t("lg_monitor")}</p>
        <div className="row" style={{ gap: 8 }}>
          <button className="btn danger" onClick={() => decide("stop_now")}><Square size={16} aria-hidden /> {t("stop_now")}</button>
          <button className="btn primary" onClick={() => decide("continue")}>{t("lg_go_on")}</button>
          <button className="btn" onClick={() => setDetails(!details)} aria-expanded={details}>{t("lg_details")}</button>
          {!settings.dnd && <button className="btn" onClick={() => stopSiren.current()}>{t("lg_mute")}</button>}
        </div>
        {details && (
          <p className="hint">
            {t("lg_rule", alert.reason.split(",").map((r) => t(`lg_r_${r}` as Key) ?? r).join(", "))} · {t("lg_sources", (ev.sources ?? []).join(", ") || t("unknown"))} · {t("lg_accuracy", ev.accuracy ?? t("unknown"))}
            {ev.thresholds ? ` · ${t("lg_thresholds", Object.entries(ev.thresholds).map(([k, v]) => `${k}=${v}`).join(", "))}` : ""} · {t("lg_raised")} <bdi className="ltr">{alert.created_at.slice(11, 19)}</bdi>
          </p>
        )}
        <p className="hint">{t("lg_note")}</p>
      </div>
    </div>
  );
}
