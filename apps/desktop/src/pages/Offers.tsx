// "News and offers" tab: every offer in the list, open ones first, with the answer given to it.
import { RefreshCw } from "lucide-react";
import { useState } from "react";
import { Empty, Loading } from "../components/common";
import { OfferBody, OfferHead } from "../components/OfferPopup";
import { ResetDialog, type ResetTarget } from "../components/ResetDialog";
import { ilDate, ilTime, offersApi, useOfferWords, type Offer, type OffersHook } from "../offers";

export function Offers({ offers }: { offers: OffersHook }) {
  const w = useOfferWords();
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [ask, setAsk] = useState<ResetTarget | null>(null);
  const st = offers.state;
  const check = async () => {
    setBusy(true); setMsg(null);
    try { await offersApi.refresh(); } catch { /* the reason is in the state: last_error */ }
    await offers.load();
    setBusy(false);
  };
  const setPopup = (on: boolean) => offersApi.setPopup(on).then(offers.load).catch((e) => setMsg(String(e)));
  const badge = (o: Offer) => {
    const [cls, text] = o.ended ? ["muted", w.over] : o.answer === "seen" ? ["ok", w.wasSeen] : o.answer === "dismissed" ? ["muted", w.wasDismissed] : o.pending ? ["warn", w.isNew] : [null, null];
    return cls && <span className={`badge ${cls}`}>{text}</span>;
  };
  const list = (items: Offer[]) => (
    <div className="offer-grid">
      {items.map((o) => (
        <article key={o.id} className={`card offer-card ${o.ended ? "ended" : ""}`} data-testid={`offer-${o.id}`}>
          <div className="offer-card-top"><OfferHead o={o} />{badge(o)}</div>
          <OfferBody o={o} onError={setMsg} onReset={setAsk} />
        </article>
      ))}
    </div>
  );
  const open = st?.offers.filter((o) => !o.ended) ?? [];
  const ended = st?.offers.filter((o) => o.ended) ?? [];
  return (
    <>
      {ask && <ResetDialog target={ask} onClose={() => setAsk(null)} />}
      <div className="page-head">
        <h2>{w.title}</h2>
        <div className="row">
          <span className="hint">{st?.last_check ? <>{w.lastCheck}: <bdi className="ltr">{ilDate(st.last_check)} {ilTime(st.last_check)}</bdi></> : w.never}</span>
          <button className="btn" disabled={busy} onClick={check}><RefreshCw size={15} className={busy ? "spin" : ""} aria-hidden /> {busy ? w.checking : w.check}</button>
        </div>
      </div>
      <div className="row space">
        <span className="hint">{w.intro}</span>
        <label className="row" style={{ gap: 6 }}><input type="checkbox" checked={st?.popup_on ?? true} disabled={!st} onChange={(e) => setPopup(e.target.checked)} /> {w.popup}</label>
      </div>
      {st?.last_error && <div className="hint" role="status">{w.failed}</div>}
      {msg && <div className="err" role="alert">{msg}</div>}
      <div className="fill-list">
        {!st ? <Loading /> : (
          <>
            <h3 className="offer-section">{w.open} ({open.length})</h3>
            {open.length ? list(open) : <div className="card"><Empty>{w.empty}</Empty></div>}
            {ended.length > 0 && <><h3 className="offer-section">{w.ended} ({ended.length})</h3>{list(ended)}</>}
          </>
        )}
      </div>
    </>
  );
}
