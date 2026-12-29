// The pop-up when an account got disconnected on this computer: which one, what it means, and one button that connects it
// again. Several accounts share one window. It closes by an answer only, and the same disconnection never opens it twice.
import { Link2, Unplug } from "lucide-react";
import { useCallback, useContext, useEffect, useRef, useState } from "react";
import { createPortal } from "react-dom";
import { accountsApi, onAccountsChanged, resultText, useAccountWords, type LostAccount } from "../accounts";
import { api } from "../api";
import { dirOf, LangCtx } from "../i18n";
import { ProviderGlyph, useDialog } from "./common";

const TOOL: Record<string, string> = { anthropic: "Claude Code", openai: "Codex", google: "Antigravity", xai: "Grok" };
const errText = (e: unknown) => String(e).replace(/^Error:\s*/, "");
const localeOf = { he: "he-IL", en: "en-GB", ar: "ar" } as const;

function LostRow({ a, busy, setBusy, onDone }: { a: LostAccount; busy: boolean; setBusy: (b: boolean) => void; onDone: () => void }) {
  const w = useAccountWords();
  const lang = useContext(LangCtx);
  const [msg, setMsg] = useState<string | null>(null);
  const tool = TOOL[a.provider] ?? a.provider;
  const inApp = a.place === "antigravity"; // Google's desktop app signs in only inside itself
  const connect = async () => {
    setBusy(true); setMsg(w.waiting);
    try { setMsg(resultText(await accountsApi.connect(a.provider, a.place, a.email), w)); } catch (e) { setMsg(errText(e)); }
    setBusy(false);
    onDone();
  };
  const answer = async (forget: boolean) => { try { await accountsApi.seen(a.key, forget); onDone(); } catch (e) { setMsg(errText(e)); } };
  return (
    <section className="lost-row" data-testid="lost-account">
      <div className="offer-head">
        <span className="offer-glyph" aria-hidden><ProviderGlyph p={a.provider} size={22} /></span>
        <div>
          <div className="offer-meta"><bdi>{tool}</bdi>{a.lost_at && <> · {w.since} <bdi>{new Date(a.lost_at).toLocaleString(localeOf[lang], { day: "2-digit", month: "2-digit", hour: "2-digit", minute: "2-digit" })}</bdi></>}</div>
          <h3 className="offer-title"><bdi>{a.email ?? w.unknownAccount}</bdi></h3>
        </div>
      </div>
      <p>{a.replaced_by ? w.replaced(tool, a.replaced_by) : w.out(tool)} {w.effect}</p>
      {inApp ? <p>{w.antigravity}</p> : a.replaced_by && <p>{a.provider === "anthropic" ? w.both : w.swap}</p>}
      {msg && <p role="status" className="lost-msg">{msg}</p>}
      <div className="offer-actions">
        {!inApp && <button className="btn primary" disabled={busy} onClick={connect} data-testid="connect-again"><Link2 size={15} aria-hidden /> {w.again}</button>}
        <button className="btn" onClick={() => answer(false)}>{busy ? w.noWait : w.later}</button>
        <button className="btn offer-all" disabled={busy} onClick={() => answer(true)}>{w.stop}</button>
      </div>
    </section>
  );
}

export function LostAccounts() {
  const w = useAccountWords();
  const lang = useContext(LangCtx);
  const [list, setList] = useState<LostAccount[]>([]);
  const [busy, setBusy] = useState(false);
  const told = useRef(new Set<string>());
  const box = useDialog(null);
  const load = useCallback(() => accountsApi.lost().then((l) => {
    setList(l);
    for (const a of l) {
      const k = `${a.key}:${a.lost_at}`;
      if (told.current.has(k)) continue;
      told.current.add(k);
      // also when the window is hidden beside the clock
      api.notifyUser(w.title, `${TOOL[a.provider] ?? a.provider}: ${a.email ?? w.unknownAccount}`).catch(() => {});
    }
  }).catch(() => {}), [w]);
  useEffect(() => {
    let un: (() => void) | undefined, gone = false;
    load();
    onAccountsChanged(load).then((u) => { if (gone) u(); else un = u; }).catch(() => {});
    const id = window.setInterval(load, 60_000);
    return () => { gone = true; un?.(); window.clearInterval(id); };
  }, [load]);
  if (!list.length) return null;
  const title = list.length > 1 ? w.titleMany(list.length) : w.title;
  return createPortal(
    <div className="drawer-bg offer-bg">
      <div ref={box} className="card drawer more-dialog offer-popup lost-popup" role="dialog" aria-modal="true" aria-label={title} tabIndex={-1} dir={dirOf(lang)} data-testid="lost-popup">
        <div className="offer-top"><span className="offer-new"><Unplug size={15} aria-hidden /> {title}</span></div>
        {list.map((a) => <LostRow key={a.key} a={a} busy={busy} setBusy={setBusy} onDone={load} />)}
      </div>
    </div>,
    document.body,
  );
}
