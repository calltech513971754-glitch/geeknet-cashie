// The pop-up of new offers (owner's request 2026-12-25): every offer waits for an answer, and the window closes only
// by "seen" or "dismiss", never by itself, by Esc or by a click outside it. Several offers are pages of one window.
import { BadgeCheck, ChevronLeft, ChevronRight, CircleHelp, ExternalLink, Tag } from "lucide-react";
import { useContext, useEffect, useRef, useState, type KeyboardEvent } from "react";
import { createPortal } from "react-dom";
import { dirOf, LangCtx } from "../i18n";
import { ilDate, ilTime, leftText, offersApi, useOfferWords, type Offer, type OffersHook } from "../offers";
import { ProviderGlyph } from "./common";

const errText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

export function OfferHead({ o }: { o: Offer }) {
  const w = useOfferWords();
  const lang = useContext(LangCtx);
  return (
    <div className="offer-head">
      <span className="offer-glyph" aria-hidden>{o.provider ? <ProviderGlyph p={o.provider} size={22} /> : <Tag size={20} />}</span>
      <div>
        <div className="offer-meta"><bdi>{o.maker}</bdi> · {w.kind[o.kind]}</div>
        <h3 className="offer-title">{o.title[lang]}</h3>
      </div>
    </div>
  );
}

/** What / for whom / until / what to do, and whether the maker confirms it. */
export function OfferBody({ o, onError }: { o: Offer; onError: (m: string) => void }) {
  const w = useOfferWords();
  const lang = useContext(LangCtx);
  const left = leftText(o, w);
  return (
    <>
      <dl className="offer-facts">
        <dt>{w.what}</dt><dd>{o.what[lang]}</dd>
        <dt>{w.who}</dt><dd>{o.who[lang]}</dd>
        {o.kind !== "news" && <>
          <dt>{w.until}</dt>
          <dd>{o.ends_at ? <><strong><bdi className="ltr">{ilDate(o.ends_at)}{o.ends_exact ? ` ${ilTime(o.ends_at)}` : ""}</bdi></strong> ({o.ends_exact ? w.israel : w.noHour}){left && <span className="offer-left"> · {left}</span>}</> : w.noEnd}</dd>
        </>}
        <dt>{w.todo}</dt><dd>{o.todo[lang]}</dd>
      </dl>
      <div className="offer-source">
        <span className={`badge nodot ${o.confirmed ? "ok" : "warn"}`}>{o.confirmed ? <BadgeCheck size={14} aria-hidden /> : <CircleHelp size={14} aria-hidden />}{o.confirmed ? w.confirmed : w.unconfirmed}</span>
        <button className="btn" onClick={() => offersApi.open(o.id).catch((e) => onError(errText(e)))}>
          <ExternalLink size={15} aria-hidden /> {o.confirmed ? w.openMaker : w.openNews} <bdi className="ltr hint">{o.host}</bdi>
        </button>
      </div>
    </>
  );
}

export function OfferPopup({ offers }: { offers: OffersHook }) {
  const w = useOfferWords();
  const lang = useContext(LangCtx);
  const [at, setAt] = useState(0);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const box = useRef<HTMLDivElement>(null);
  const back = useRef<Element | null>(null);
  const waiting = offers.state?.popup_on ? offers.state.offers.filter((o) => o.pending) : [];
  const open = waiting.length > 0;
  const i = Math.min(at, waiting.length - 1);
  const o = waiting[i];
  // the window itself takes the focus, not a button: a key pressed while it comes up answers nothing
  useEffect(() => {
    if (!open) return;
    back.current = document.activeElement;
    box.current?.focus();
    return () => { if (back.current instanceof HTMLElement) back.current.focus(); };
  }, [open]);
  if (!o) return null;

  const reply = async (ids: string[], a: "seen" | "dismissed") => {
    if (busy) return;
    setBusy(true); setMsg(null);
    try { await offers.answer(ids, a); box.current?.focus(); } catch (e) { setMsg(errText(e)); }
    setBusy(false);
  };
  const keepFocus = (e: KeyboardEvent) => {
    if (e.key !== "Tab" || !box.current) return;
    const all = [...box.current.querySelectorAll<HTMLElement>("button:not(:disabled)")];
    const now = document.activeElement;
    if (e.shiftKey && (now === all[0] || now === box.current)) { e.preventDefault(); all[all.length - 1].focus(); }
    else if (!e.shiftKey && now === all[all.length - 1]) { e.preventDefault(); all[0].focus(); }
  };
  const rtl = dirOf(lang) === "rtl";
  const Prev = rtl ? ChevronRight : ChevronLeft;
  const Next = rtl ? ChevronLeft : ChevronRight;
  return createPortal(
    <div className="drawer-bg offer-bg">
      <div ref={box} className="card drawer more-dialog offer-popup" role="dialog" aria-modal="true" aria-label={`${w.newOffer}: ${o.title[lang]}`} tabIndex={-1} dir={dirOf(lang)} onKeyDown={keepFocus} data-testid="offer-popup">
        <div className="offer-top">
          <span className="offer-new"><Tag size={15} aria-hidden /> {w.newOffer}</span>
          {waiting.length > 1 && (
            <div className="offer-pages">
              <button className="btn icon-only" aria-label={w.prev} title={w.prev} disabled={i === 0} onClick={() => setAt(i - 1)}><Prev size={16} aria-hidden /></button>
              <span aria-live="polite">{i + 1} {w.of} {waiting.length}</span>
              <button className="btn icon-only" aria-label={w.next} title={w.next} disabled={i === waiting.length - 1} onClick={() => setAt(i + 1)}><Next size={16} aria-hidden /></button>
            </div>
          )}
        </div>
        <OfferHead o={o} />
        <OfferBody o={o} onError={setMsg} />
        {msg && <div className="err" role="alert">{msg}</div>}
        <div className="offer-actions">
          <button className="btn primary" disabled={busy} onClick={() => reply([o.id], "seen")}>{w.seen}</button>
          <button className="btn" disabled={busy} onClick={() => reply([o.id], "dismissed")}>{w.dismiss}</button>
          {waiting.length > 1 && <button className="btn offer-all" disabled={busy} onClick={() => reply(waiting.map((x) => x.id), "seen")}>{w.seenAll} ({waiting.length})</button>}
        </div>
        <p className="hint offer-note">{w.stays}</p>
      </div>
    </div>,
    document.body,
  );
}
