// Every Claude account that works on this computer, each with its own state, and adding one more beside them.
import { Copy, Plus, Unplug } from "lucide-react";
import { useEffect, useState } from "react";
import { accountsApi, onAccountsChanged, openWith, resultText, useAccountWords, type ClaudeAccount } from "../accounts";
import { api } from "../api";
import { More } from "./common";

const errText = (e: unknown) => String(e).replace(/^Error:\s*/, "");

export function ClaudeAccounts() {
  const w = useAccountWords();
  const [list, setList] = useState<ClaudeAccount[] | null>(null);
  const [busy, setBusy] = useState(false);
  const [msg, setMsg] = useState<string | null>(null);
  const [ask, setAsk] = useState<string | null>(null);
  // before the first check, and while it runs, nothing is known: that is not "no account"
  const load = () => api.claudeUsageState().then((u) => setList(u.accounts ?? (u.state === "busy" || (u.state === "never" && u.auto !== false) ? null : []))).catch(() => setList([]));
  const checking = list == null;
  useEffect(() => {
    let un: (() => void) | undefined, gone = false;
    load();
    onAccountsChanged(load).then((u) => { if (gone) u(); else un = u; }).catch(() => {});
    return () => { gone = true; un?.(); };
  }, []);
  // the news of a change may come a moment before the answer is ready to be read
  useEffect(() => {
    if (!checking) return;
    const id = window.setInterval(load, 2000);
    return () => window.clearInterval(id);
  }, [checking]);
  const run = async (f: () => Promise<string>, first: string | null) => {
    setBusy(true); setMsg(first);
    try { setMsg(await f()); } catch (e) { setMsg(errText(e)); }
    setBusy(false);
    load();
  };
  const connect = (place: string | null, email: string | null) => run(async () => resultText(await accountsApi.connect("anthropic", place, email), w), w.waiting);
  return (
    <section className="claude-accounts" data-testid="claude-accounts">
      <p>{w.claudeWhy}</p>
      {checking && <p className="hint" role="status">{w.checking}</p>}
      {list && !list.length && <p className="hint">{w.none}</p>}
      <ul className="claude-list">
        {(list ?? []).map((a) => (
          <li key={a.place} className="claude-account">
            <span className="who"><strong><bdi>{a.email ?? w.unknownAccount}</bdi></strong> <small className="hint" title={a.folder ?? undefined}>{a.usual ? w.usual : a.added ? w.own : <bdi dir="ltr">{a.folder?.split(/[\\/]/).pop()}</bdi>}</small> <span className={`badge ${a.state === "ok" || a.state === "no_report" ? "ok" : "warn"}`}>{w.state[a.state] ?? a.state}</span></span>
            {a.state === "login_needed" && <button className="btn" disabled={busy} onClick={() => connect(a.place, a.email)}>{w.signIn}</button>}
            {!a.usual && a.folder && a.state !== "login_needed" && <button className="btn icon-only" aria-label={`${w.copy}: ${a.email ?? ""}`} title={w.copy} onClick={() => navigator.clipboard.writeText(openWith(a.folder!)).then(() => setMsg(w.copied), () => setMsg(w.noCopy))}><Copy size={14} aria-hidden /></button>}
            {a.added && a.folder && <button className="btn icon-only" disabled={busy} aria-label={`${w.remove}: ${a.email ?? ""}`} title={w.remove} onClick={() => setAsk(a.folder)}><Unplug size={14} aria-hidden /></button>}
            {ask != null && ask === a.folder && (
              <span className="claude-remove" role="group" aria-label={w.remove}>{w.removeAsk}
                <button className="btn danger" disabled={busy} onClick={() => { setAsk(null); void run(async () => { await accountsApi.remove(a.folder!); return ""; }, null); }}>{w.removeGo}</button>
                <button className="btn" onClick={() => setAsk(null)}>{w.later}</button>
              </span>
            )}
          </li>
        ))}
      </ul>
      {msg && <p role="status">{msg}</p>}
      <p><button className="btn primary" disabled={busy} onClick={() => connect(null, null)} data-testid="add-claude"><Plus size={14} aria-hidden /> {w.add}</button></p>
    </section>
  );
}

/** The button in the header of the subscriptions card. */
export function ClaudeAccountsButton() {
  const w = useAccountWords();
  return <More title={w.claude} work label={<><Plus size={14} aria-hidden /><span className="wide-only">{w.add}</span></>}><ClaudeAccounts /></More>;
}
