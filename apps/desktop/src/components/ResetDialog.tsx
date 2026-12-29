// Using a reset that is saved in the Codex account: says what happens, and that it can't be taken back, before the click.
import { RotateCcw } from "lucide-react";
import { useContext, useState } from "react";
import { createPortal } from "react-dom";
import { dirOf, LangCtx } from "../i18n";
import { ilDate, ilTime } from "../offers";
import { resetsApi, useResetWords, type ResetOutcome } from "../resets";
import { useDialog } from "./common";

export type ResetTarget = { accountId: string | null; creditId: string | null; who: string | null; expiresAt: string | null };

export function ResetDialog({ target, onClose }: { target: ResetTarget; onClose: (o: ResetOutcome | null) => void }) {
  const w = useResetWords();
  const lang = useContext(LangCtx);
  const [busy, setBusy] = useState(false);
  const [out, setOut] = useState<ResetOutcome | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const box = useDialog(busy ? null : () => onClose(out));
  const go = async () => {
    if (busy) return;
    setBusy(true); setErr(null); setOut(null);
    try { setOut(await resetsApi.use(target.accountId, target.creditId)); } catch (e) { setErr(`${w.failed}: ${String(e).replace(/^Error:\s*/, "")}`); }
    setBusy(false);
  };
  const again = !out || out === "unknown";
  return createPortal(
    <div className="drawer-bg">
      <div ref={box} className="card drawer more-dialog" role="alertdialog" aria-modal="true" aria-label={w.title} dir={dirOf(lang)} data-testid="reset-dialog">
        <h3><RotateCcw size={18} aria-hidden /> {w.title}</h3>
        {target.who && <p>{w.account}: <strong><bdi>{target.who}</bdi></strong></p>}
        <p>{w.what}</p>
        <p><strong>{w.noUndo}</strong></p>
        <p className="hint">{target.expiresAt ? <>{w.expires} <bdi className="ltr">{ilDate(target.expiresAt)} {ilTime(target.expiresAt)}</bdi></> : w.noDate}</p>
        {out && <div className={`banner ${out === "reset" ? "ok" : "demo"}`} role="status" data-testid="reset-result">{w[out]}</div>}
        {err && <div className="err" role="alert">{err}</div>}
        <div className="row" style={{ marginTop: 12 }}>
          {again && <button className="btn primary" disabled={busy} onClick={go}>{busy ? w.busy : w.go}</button>}
          <button className="btn" disabled={busy} onClick={() => onClose(out)}>{out ? w.close : w.keep}</button>
        </div>
      </div>
    </div>,
    document.body,
  );
}
