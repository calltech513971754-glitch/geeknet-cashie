// The pop-up of new offers (owner's request 2026-12-25): every offer waits for an answer, and the window closes only
// by "seen" or "dismiss", never by itself, by Esc or by a click outside it. Several offers are pages of one window.
import { BadgeCheck, ChevronLeft, ChevronRight, CircleHelp, ExternalLink, RotateCcw, Tag, UserCheck, UserX } from "lucide-react";
import { useContext, useState } from "react";
import { createPortal } from "react-dom";
import { dirOf, LangCtx } from "../i18n";
import { ilDate, ilTime, leftText, offersApi, useOfferWords, type Offer, type OffersHook } from "../offers";
import { useResetWords } from "../resets";
import { ProviderGlyph, useDialog } from "./common";
import { ResetDialog, type ResetTarget } from "./ResetDialog";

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
export function OfferBody({ o, onError, onReset }: { o: Offer; onError: (m: string) => void; onReset: (t: ResetTarget) => void }) {
  const w = useOfferWords();
  const lang = useContext(LangCtx);
  const rw = useResetWords();
  const left = leftText(o, w);
  const fit = o.fit && o.fit !== "other" ? o.fit : null;
  return (
    <>
      {fit && <p className={`offer-fit ${fit}`} data-testid="offer-fit">{fit === "yes" ? <UserCheck size={15} aria-hidden /> : fit === "unknown" ? <CircleHelp size={15} aria-hidden /> : <UserX size={15} aria-hidden />} {w.fit[fit]}{fit === "yes" && o.fit_accounts?.length ? <>: <bdi className="ltr">{o.fit_accounts.join(", ")}</bdi></> : null}</p>}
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
        {!o.saved_reset && <span className={`badge nodot ${o.confirmed ? "ok" : "warn"}`}>{o.confirmed ? <BadgeCheck size={14} aria-hidden /> : <CircleHelp size={14} aria-hidden />}{o.confirmed ? w.confirmed : w.unconfirmed}</span>}
        {o.saved_reset?.account_id && !o.ended && <button className="btn primary" onClick={() => onReset({ accountId: o.saved_reset!.account_id, creditId: o.saved_reset!.credit_id, who: o.fit_accounts?.[0] ?? null, expiresAt: o.ends_at })} data-testid="offer-reset"><RotateCcw size={15} aria-hidden /> {rw.use}</button>}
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
  /** what he pressed on, kept as it was: the list changes while the reset runs, and this window stays to say what came out */
  const [ask, setAsk] = useState<ResetTarget | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  // it waits for an answer: Esc does nothing, and the window itself takes the focus, not a button
  const box = useDialog(null);
  const waiting = offers.state?.popup_on ? offers.state.offers.filter((o) => o.pending) : [];
  const i = Math.min(at, waiting.length - 1);
  const o = waiting[i];
  const asking = ask && <ResetDialog target={ask} onClose={() => setAsk(null)} />;
  // the same shape in both cases, so the reset window keeps what it shows
  if (!o) return <>{null}{asking}</>;

  const reply = async (ids: string[], a: "seen" | "dismissed") => {
    if (busy) return;
    setBusy(true); setMsg(null);
    try { await offers.answer(ids, a); box.current?.focus(); } catch (e) { setMsg(errText(e)); }
    setBusy(false);
  };
  const rtl = dirOf(lang) === "rtl";
  const Prev = rtl ? ChevronRight : ChevronLeft;
  const Next = rtl ? ChevronLeft : ChevronRight;
  return <>{createPortal(
    <div className="drawer-bg offer-bg">
      <div ref={box} className="card drawer more-dialog offer-popup" role="dialog" aria-modal="true" aria-label={`${w.newOffer}: ${o.title[lang]}`} tabIndex={-1} dir={dirOf(lang)} data-testid="offer-popup">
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
        <OfferBody o={o} onError={setMsg} onReset={setAsk} />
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
  )}{asking}</>;
}
