// Dramatic "Fable started" alarm for the timer pop-up: a siren and a flashing red banner the
// first time the app sees a conversation on a Fable model become active (a real request within
// the last 10 minutes, counted by the app; old re-read events keep their own time, see PR 48).
// Each conversation alarms once. Settings switch: "fable_siren" = "off" turns it off on this PC.
import { Bell, ExternalLink, X } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, inTauri, onDataChanged, onFableRemind } from "../api";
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
  syncFableAlarm();
};
/** Copies the switch and "נא לא להפריע" to the database, where the background loop reads them. */
export const syncFableAlarm = () => { void biz.setFableAlarm(fableSirenOn(), loadLoopSettings().dnd).catch(() => {}); };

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
    // a chat in the Claude app itself has no request rows: the background loop reads its model picker
    let app: FableSession[] = [];
    try {
      const a = inTauri ? await biz.claudeAppFable() : null;
      if (a) app = [{ session_id: a.id, title: `${a.label} · צ'אט באפליקציית Claude`, account: null, channel: "desktop", provider: "anthropic", last: new Date(now).toISOString(), tokens: null, row: {} as FableSession["row"] }];
    } catch { /* older backend or not Windows */ }
    setList([...(test ? [test] : []), ...app, ...real]);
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
    syncFableAlarm();
    window.addEventListener("loop-settings-changed", syncFableAlarm);
    return () => window.removeEventListener("loop-settings-changed", syncFableAlarm);
  }, []);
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
    // in the app Windows plays the chime (background loop); here only the test button's pretend session
    if (inTauri) { if (f.every((id) => id.startsWith("test-")) && !loadLoopSettings().dnd) biz.playFableChime().catch(() => {}); }
    else if (!loadLoopSettings().dnd) { stop.current(); stop.current = playSoftChime(); }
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
      if (!inTauri && !loadLoopSettings().dnd) { stop.current(); stop.current = playSoftChime(); }
    }).then((u) => { un = u; });
    return () => un?.();
  }, []);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => { if (!note) return; const h = window.setTimeout(() => setNote(null), 8000); return () => window.clearTimeout(h); }, [note]);
  // the reminder must lead straight to the conversation: nobody should have to look for it
  const jump = (s: FableSession) => {
    const done = s.session_id.startsWith("claude-app-")
      ? biz.claudeAppFocus().then((ok) => (ok ? "החלון של Claude עלה לפניך. השיחה על Fable היא זו שפתוחה בו." : "לא נמצא חלון פתוח של אפליקציית Claude"))
      : biz.openConversation(s.provider ?? "anthropic", s.session_id, s.channel).then((exact) => biz.openedText(exact));
    done.then(setNote).catch((e) => setNote(String(e).replace(/^Error:\s*/, "")));
  };
  const shown = list.filter((s) => !hidden.includes(s.session_id));
  if (!fableSirenOn() || shown.length === 0) return null;
  const flashing = round > 0 || shown.some((s) => fresh.includes(s.session_id));
  return (
    <div key={round} className={`fable-alarm ${flashing ? "flash" : ""}`} role="status" data-testid="fable-alarm">
      <Bell size={18} className="fa-icon" />
      <div className="fa-text">
        <strong>{shown.length === 1 ? "תזכורת: שיחת Fable פעילה" : `תזכורת: ${shown.length} שיחות Fable פעילות`}</strong>
        {shown.map((s) => (
          <span key={s.session_id} className="fa-conv">
            <span className="fa-name">{cleanName(s.title) ?? `#${s.session_id.slice(0, 8)}`}</span>
            {!s.session_id.startsWith("test-") && <button className="btn fa-open" data-testid="fable-open" title="פתח את השיחה הזו" onClick={() => jump(s)}><ExternalLink size={13} /> פתח שיחה</button>}
          </span>
        ))}
        {note && <span className="fa-note">{note}</span>}
        <span className="fa-sub">מודל יקר. תזכורת חוזרת כל 5 דקות עד שמחליפים מודל או שהשיחה נעצרת.</span>
      </div>
      <span className="fa-tools">
        <button className="icon-btn sm" title="הבנתי" aria-label="הבנתי" onClick={() => { stop.current(); setHidden(list.map((s) => s.session_id)); }}><X size={14} /></button>
      </span>
    </div>
  );
}
