// Dramatic "Fable started" alarm for the timer pop-up: a siren and a flashing red banner the
// first time the app sees a conversation on a Fable model become active (a real request within
// the last 10 minutes, counted by the app; old re-read events keep their own time, see PR 48).
// Each conversation alarms once. Settings switch: "fable_siren" = "off" turns it off on this PC.
import { Bell, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, onDataChanged, onFableRemind } from "../api";
import { biz } from "../bizApi";
import { cleanName } from "../format";
import { activeFable, type FableSession } from "./FableWatch";
import { loadLoopSettings, playSoftChime } from "./LoopGuard";

export const FABLE_SIREN_KEY = "fable_siren";
const SIRENED_KEY = "fable_siren_alerted";
const OPENED_KEY = "fable_popup_opened";
const TEST_KEY = "fable_test_at";
const TEST_MS = 60_000;

/** Settings "test" button: a pretend Fable conversation for one minute, and the pop-up comes up. */
export async function testFableAlarm(): Promise<void> {
  localStorage.setItem(TEST_KEY, String(Date.now()));
  await biz.openTimersWindow();
}

function testSession(now: number): FableSession | null {
  const at = Number(localStorage.getItem(TEST_KEY) ?? 0);
  if (!at || now - at > TEST_MS) return null;
  return { session_id: `test-${at}`, title: "בדיקת התראה (לא שיחה אמיתית)", account: null, channel: null, provider: "anthropic", last: new Date(at).toISOString(), tokens: null, row: {} as FableSession["row"] };
}

export const fableSirenOn = () => localStorage.getItem(FABLE_SIREN_KEY) !== "off";
export const setFableSiren = (on: boolean) => {
  localStorage.setItem(FABLE_SIREN_KEY, on ? "on" : "off");
  // the background check that opens the pop-up while the windows are hidden reads it from the database
  void biz.setFableAlarm(on).catch(() => {});
};

/** Ids not seen under `key` yet; records them (shared by every window of the app on this PC). */
export function takeFresh(key: string, ids: string[]): string[] {
  let seen: string[] = [];
  try { seen = JSON.parse(localStorage.getItem(key) ?? "[]"); } catch { seen = []; }
  const fresh = ids.filter((id) => !seen.includes(id));
  if (fresh.length) localStorage.setItem(key, JSON.stringify([...seen, ...fresh].slice(-200)));
  return fresh;
}

/** Active Fable conversations, refreshed on new data and every 10 s. */
export function useActiveFable(enabled = true): FableSession[] {
  const [list, setList] = useState<FableSession[]>([]);
  const load = useCallback(async () => {
    if (!enabled) { setList([]); return; }
    const now = Date.now();
    const test = testSession(now);
    let real: FableSession[] = [];
    try { real = activeFable(await api.listRequests({ provider: "anthropic", limit: 300 }), now); } catch { /* keep the test row */ }
    setList(test ? [test, ...real] : real);
  }, [enabled]);
  useEffect(() => {
    load().catch(() => {});
    let un: (() => void) | undefined;
    onDataChanged(() => { load().catch(() => {}); }).then((u) => { un = u; });
    const iv = window.setInterval(() => { load().catch(() => {}); }, 10_000);
    const onStorage = (e: StorageEvent) => { if (e.key === TEST_KEY) load().catch(() => {}); };
    window.addEventListener("storage", onStorage);
    return () => { un?.(); window.clearInterval(iv); window.removeEventListener("storage", onStorage); };
  }, [load]);
  return list;
}

/** Main window: brings the timer pop-up up the moment a new Fable conversation starts. */
export function FablePopupOpener() {
  const list = useActiveFable(fableSirenOn());
  useEffect(() => {
    if (!fableSirenOn() || list.length === 0) return;
    const real = list.filter((s) => !s.session_id.startsWith("test-")).map((s) => s.session_id);
    if (takeFresh(OPENED_KEY, real).length) biz.openTimersWindow().catch(() => {});
  }, [list]);
  return null;
}

/** Banner at the top of the timer pop-up: one soft chime per new Fable conversation and a gentle pulse (the owner found a siren too much). */
export function FableAlarm({ list }: { list: FableSession[] }) {
  const [hidden, setHidden] = useState<string[]>([]);
  const [fresh, setFresh] = useState<string[]>([]);
  const stop = useRef<() => void>(() => {});
  useEffect(() => {
    if (!fableSirenOn() || list.length === 0) return;
    const f = takeFresh(SIRENED_KEY, list.map((s) => s.session_id));
    if (!f.length) return;
    setFresh((p) => [...p, ...f]);
    setHidden((h) => h.filter((id) => !f.includes(id)));
    if (!loadLoopSettings().dnd) { stop.current(); stop.current = playSoftChime(); }
  }, [list]);
  useEffect(() => () => stop.current(), []);
  // repeat reminder every few minutes while Fable is still active: chime again, pulse again, banner back
  const [round, setRound] = useState(0);
  const active = useRef(false);
  active.current = list.length > 0;
  useEffect(() => {
    let un: (() => void) | undefined;
    onFableRemind(() => {
      if (!fableSirenOn() || !active.current) return;
      setHidden([]);
      setRound((r) => r + 1);
      if (!loadLoopSettings().dnd) { stop.current(); stop.current = playSoftChime(); }
    }).then((u) => { un = u; });
    return () => un?.();
  }, []);
  const shown = list.filter((s) => !hidden.includes(s.session_id));
  if (!fableSirenOn() || shown.length === 0) return null;
  const flashing = round > 0 || shown.some((s) => fresh.includes(s.session_id));
  return (
    <div key={round} className={`fable-alarm ${flashing ? "flash" : ""}`} role="status" data-testid="fable-alarm">
      <Bell size={18} className="fa-icon" />
      <div className="fa-text">
        <strong>{shown.length === 1 ? "תזכורת: שיחת Fable פעילה" : `תזכורת: ${shown.length} שיחות Fable פעילות`}</strong>
        <span>{shown.map((s) => cleanName(s.title) ?? `#${s.session_id.slice(0, 8)}`).join(" · ")}</span>
        <span className="fa-sub">מודל יקר. תזכורת חוזרת כל 5 דקות עד שמחליפים מודל או שהשיחה נעצרת.</span>
      </div>
      <span className="fa-tools">
        <button className="icon-btn sm" title="הבנתי" aria-label="הבנתי" onClick={() => { stop.current(); setHidden(list.map((s) => s.session_id)); }}><X size={14} /></button>
      </span>
    </div>
  );
}
