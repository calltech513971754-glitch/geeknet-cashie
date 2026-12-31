// Subscriptions: one card per subscription with its own ON/OFF button, usage and control state.
// Attribution is never guessed: identities are linked explicitly, the rest waits under "ממתין לשיוך".
import { Power } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api } from "../api";
import { biz, channelHe, controlHe, type PendingAccount, type SubItem, type Subscription } from "../bizApi";
import { Bidi, Card, Empty, Loading, More, Pager, ProviderGlyph, useDialog, usePaged } from "../components/common";
import { stamp } from "../format";
import { providerTab } from "../i18n";
import type { Account } from "../types";

const providers = Object.keys(providerTab);
const planKinds = ["Free", "Pro", "Plus", "Max", "Ultra", "Team", "Business", "Enterprise", "API"];
const fmtTok = (n: number | null) => (n == null ? "לא ידוע" : n.toLocaleString("en-US"));
/** An identity as the user reads it. `unnamed:<provider>` = that provider's activity without any account name. */
export function linkText(kind: string, value: string): string {
  if (kind === "account_id" && value.startsWith("unnamed:")) return `פעילות ${providerTab[value.slice(8)] ?? value.slice(8)} בלי שם חשבון`;
  const k: Record<string, string> = { account_id: "מזהה חשבון", email: "דוא״ל", api_account: "חשבון API", config_dir: "תיקיית הגדרות" };
  return `${k[kind] ?? kind}: ${value}`;
}
const when = (s: string | null) => (s ? new Date(s).toLocaleString("he-IL", { day: "numeric", month: "numeric", hour: "2-digit", minute: "2-digit" }) : "—");

export function Subscriptions({ provider }: { provider: string | null }) {
  const [items, setItems] = useState<SubItem[]>([]);
  const [ready, setReady] = useState(false);
  const [pending, setPending] = useState<PendingAccount[]>([]);
  const [accounts, setAccounts] = useState<Account[]>([]);
  const [msg, setMsg] = useState<string | null>(null);
  const [confirmOff, setConfirmOff] = useState<SubItem | null>(null);
  const [form, setForm] = useState({ provider: provider ?? "anthropic", label: "", email: "", plan: "", workspace: "" });
  const [linkFor, setLinkFor] = useState<Record<string, string>>({});
  const [edit, setEdit] = useState<Subscription | null>(null);
  const [confirmDel, setConfirmDel] = useState<SubItem | null>(null);

  const load = useCallback(() => {
    biz.subscriptions().then((r) => { setItems(r.items); setPending(r.pending); setReady(true); }).catch((e) => setMsg(String(e)));
    api.listAccounts().then(setAccounts).catch(() => setAccounts([]));
  }, []);
  useEffect(() => { load(); const iv = window.setInterval(load, 5000); return () => window.clearInterval(iv); }, [load]);

  const shown = items.filter((i) => !provider || i.subscription.provider === provider);
  const editBox = useDialog(() => setEdit(null));
  const delBox = useDialog(() => setConfirmDel(null));
  const offBox = useDialog(() => setConfirmOff(null));
  const paged = usePaged(shown, 132, 0, 290);
  const run = async (f: () => Promise<unknown>, ok: string) => {
    try { await f(); setMsg(ok); } catch (e) { setMsg("שגיאה: " + String(e)); }
    load();
  };

  const power = async (it: SubItem, on: boolean) => {
    setConfirmOff(null);
    try {
      const r = await biz.setPower(it.subscription.id, on, on ? undefined : "כיבוי ידני");
      const stopped = r.results.filter((x) => x.outcome.startsWith("stopped")).length;
      const failed = r.results.filter((x) => x.outcome === "failed" || x.outcome === "stop_failed").length;
      setMsg(on ? `${it.subscription.label}: הופעל. ריצות שנעצרו לא מופעלות מחדש אוטומטית.`
        : `${it.subscription.label}: כבוי. בקשות חדשות בערוצים הנשלטים ייחסמו.${r.results.length ? ` נעצרו ${stopped} ריצות${failed ? `, ${failed} נכשלו` : ""}.` : ""}`);
    } catch (e) { setMsg("שגיאה: " + String(e)); }
    load();
  };

  const add = () => run(async () => {
    const s = await biz.addSubscription({ provider: form.provider, label: form.label.trim(), account_email: form.email.trim() || null, plan_kind: form.plan || null, workspace: form.workspace.trim() || null });
    if (form.email.trim()) await biz.linkSubscription(s.id, "email", form.email.trim());
    setForm({ ...form, label: "", email: "", workspace: "" });
  }, "המנוי נוסף");

  return (
    <div className="page">
      {msg && <div className="banner demo" role="status">{msg}</div>}
      <Card title="מנוי חדש" extra={<More iconOnly title="איך מזהים לאיזה מנוי שייכת בקשה"><p>בקשה משויכת למנוי רק לפי מזהה מוכח: מזהה החשבון שהכלי מדווח, כתובת הדוא"ל שהכלי מדווח, או חשבון API שהמפתח שלו שמור כאן. אין ניחוש לפי שעה, שם שיחה או דוא"ל דומה.</p><p>פעילות שלא ניתן לשייך מופיעה תחת "ממתין לשיוך", ואפשר לשייך אותה ידנית. שיוך מאוחר חל גם על הבקשות הקודמות של אותו מזהה.</p></More>}>
        <div className="mini-form">
          <select aria-label="ספק" value={form.provider} onChange={(e) => setForm({ ...form, provider: e.target.value })}>
            {providers.map((p) => <option key={p} value={p}>{providerTab[p]}</option>)}
          </select>
          <input aria-label="שם המנוי" placeholder="שם (למשל: Claude עבודה)" value={form.label} onChange={(e) => setForm({ ...form, label: e.target.value })} />
          <input aria-label="דוא״ל החשבון" className="ltr" placeholder="name@example.com" value={form.email} onChange={(e) => setForm({ ...form, email: e.target.value })} />
          <select aria-label="סוג תוכנית" value={form.plan} onChange={(e) => setForm({ ...form, plan: e.target.value })}>
            <option value="">תוכנית: לא ידוע</option>
            {planKinds.map((k) => <option key={k} value={k}>{k}</option>)}
          </select>
          <input aria-label="Workspace או ארגון" placeholder="Workspace / ארגון (רשות)" value={form.workspace} onChange={(e) => setForm({ ...form, workspace: e.target.value })} />
          <button className="btn primary" disabled={!form.label.trim()} onClick={add}>הוסף מנוי</button>
        </div>
      </Card>

      <div className="split wide-left grow">
        <Card className="fit-card" title={ready ? `מנויים (${shown.length})` : "מנויים"}>
          <div className="fit" ref={paged.ref}>
            {!ready && <Loading />}
            {ready && shown.length === 0 && <Empty>אין מנויים. הוסף מנוי לכל חשבון שיש לך אצל ספק, ואז שייך אליו את המזהים שלו.</Empty>}
            <div className="sub-grid">
              {paged.slice.map((it) => {
                const s = it.subscription; const pw = it.power;
                const [cls, label] = controlHe[pw.control] ?? ["muted", pw.control];
                return (
                  <div key={s.id} className="sub-card" data-testid={`sub-${s.id}`}>
                    <div className="row space">
                      <span className="row" style={{ gap: 6, minWidth: 0 }}><ProviderGlyph p={s.provider} size={18} /> <span className="label">{s.label}</span>{s.plan_kind && <span className="badge nodot muted">{s.plan_kind}</span>}</span>
                      <button className={`btn power ${pw.power}`} aria-pressed={pw.power === "on"} aria-label={`${s.label}: ${pw.power === "on" ? "פועל, לחץ לכיבוי" : "כבוי, לחץ להפעלה"}`}
                        onClick={() => (pw.power === "on" ? setConfirmOff(it) : power(it, true))}><Power size={15} /> {pw.power === "on" ? "ON" : "OFF"}</button>
                    </div>
                    <div className="row" style={{ gap: 6 }}>
                      <span className={`badge ${cls}`}>{label}</span>
                      {s.account_email && <span className="hint" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis" }}><Bidi>{s.account_email}</Bidi></span>}
                    </div>
                    <div className="hint" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }} title="24 השעות האחרונות">
                      24 שעות: {it.usage_24h.requests} בקשות · טוקנים {fmtTok(it.usage_24h.tokens_known)}{it.usage_24h.requests_without_tokens ? ` (+${it.usage_24h.requests_without_tokens} בלי נתון)` : ""} · עלות API {it.usage_24h.cost_known_usd ? `$${it.usage_24h.cost_known_usd}` : "לא ידוע"}
                    </div>
                    <div className="row space" style={{ gap: 6 }}>
                      <span className="hint" style={{ margin: 0, overflow: "hidden", textOverflow: "ellipsis", whiteSpace: "nowrap" }}>פעילות: {it.usage_30d.last_activity_at ? stamp(it.usage_30d.last_activity_at) : "—"} · {it.links.length} מזהים</span>
                      <button className="btn" onClick={() => setEdit({ ...s })}>ערוך</button>
                      <button className="btn danger" onClick={() => setConfirmDel(it)}>מחק</button>
                      <More iconOnly title={`שליטה במנוי ${s.label}`}>
                        <p><strong>נשלט בפועל (ON/OFF חוסם):</strong> {pw.enforced_channels.length ? pw.enforced_channels.map((c) => channelHe[c] ?? c).join(", ") : "אין"}</p>
                        <p><strong>ניטור בלבד (אין דרך רשמית לחסום):</strong> {pw.monitor_only_channels.map((c) => channelHe[c] ?? c).join(", ") || "—"}</p>
                        <p>ריצות מנוהלות פעילות: {pw.running_managed}. שינוי אחרון: {when(pw.changed_at)}{pw.reason ? ` (${pw.reason})` : ""}.</p>
                        <p><strong>מזהים משויכים:</strong> {it.links.length ? "" : "אין. בקשות לא ישויכו למנוי הזה עד שתשייך מזהה."}</p>
                        {it.links.map((l) => (
                          <p key={`${l.match_kind}:${l.match_value}`} className="row space" style={{ gap: 6 }}>
                            <span><Bidi>{linkText(l.match_kind, l.match_value)}</Bidi></span>
                            <button className="btn" onClick={() => run(() => biz.unlinkSubscription(l.match_kind, l.match_value), "השיוך בוטל. הבקשות של המזהה חזרו ל\"ממתין לשיוך\".")}>בטל שיוך</button>
                          </p>
                        ))}
                        {pw.last_results.length > 0 && <p><strong>תוצאות אחרונות:</strong> {pw.last_results.slice(0, 5).map((r) => `${when(r.at)} ${channelHe[r.channel] ?? r.channel}: ${r.outcome}${r.detail ? ` (${r.detail})` : ""}`).join(" · ")}</p>}
                        <p><strong>שיוך חשבון API (המפתח שלו נשמר במסך "חשבונות API"):</strong></p>
                    <div className="mini-form">
                      <select aria-label="שייך חשבון API" value={linkFor[s.id] ?? ""} onChange={(e) => setLinkFor({ ...linkFor, [s.id]: e.target.value })}>
                        <option value="">שייך חשבון API…</option>
                        {accounts.filter((a) => a.provider === s.provider).map((a) => <option key={a.id} value={a.id}>{a.display_name}</option>)}
                      </select>
                      <button className="btn" disabled={!linkFor[s.id]} onClick={() => run(() => biz.linkSubscription(s.id, "api_account", linkFor[s.id]), "החשבון שויך למנוי")}>שייך</button>
                    </div>
                        <p>כיבוי לא מוחק מפתחות, לא חוסם אתרים, לא מתנתק מהחשבון ולא עוצר מנויים אחרים. בקשה שכבר נשלחה לספק עשויה להיות מחויבת. הפעלה מחדש לא מפעילה ריצות שנעצרו.</p>
                      </More>
                    </div>
                  </div>
                );
              })}
            </div>
          </div>
          <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
        </Card>

        <Card className="fit-card" title={ready ? `ממתין לשיוך (${pending.length})` : "ממתין לשיוך"}>
          {!ready ? <Loading /> : <PendingList pending={pending} items={items} onLink={(subId, kind, value) => run(() => biz.linkSubscription(subId, kind, value), "שויך. הבקשות הקודמות של המזהה הזה עברו למנוי.")} />}
        </Card>
      </div>

      {edit && (
        <div className="drawer-bg" onClick={() => setEdit(null)}>
          <div ref={editBox} className="card drawer" role="dialog" aria-modal="true" aria-label="עריכת מנוי" onClick={(e) => e.stopPropagation()} style={{ width: "min(560px, 92vw)" }}>
            <h3>עריכת מנוי</h3>
            <div className="mini-form" style={{ flexWrap: "wrap" }}>
              <input aria-label="שם המנוי" value={edit.label} onChange={(e) => setEdit({ ...edit, label: e.target.value })} />
              <input aria-label="דוא״ל החשבון" className="ltr" placeholder="name@example.com" value={edit.account_email ?? ""} onChange={(e) => setEdit({ ...edit, account_email: e.target.value || null })} />
              <select aria-label="סוג תוכנית" value={edit.plan_kind ?? ""} onChange={(e) => setEdit({ ...edit, plan_kind: e.target.value || null })}>
                <option value="">תוכנית: לא ידוע</option>
                {planKinds.map((k) => <option key={k} value={k}>{k}</option>)}
              </select>
              <input aria-label="Workspace או ארגון" placeholder="Workspace / ארגון (רשות)" value={edit.workspace ?? ""} onChange={(e) => setEdit({ ...edit, workspace: e.target.value || null })} />
            </div>
            <p className="hint">שינוי הדוא״ל כאן לא משייך בקשות. כדי לשייך, בחר מנוי ליד המזהה ב"ממתין לשיוך".</p>
            <div className="row">
              <button className="btn primary" disabled={!edit.label.trim()} onClick={() => { const e = edit; setEdit(null); run(() => biz.updateSubscription(e), "המנוי עודכן"); }}>שמור</button>
              <button className="btn" onClick={() => setEdit(null)}>ביטול</button>
            </div>
          </div>
        </div>
      )}

      {confirmDel && (
        <div className="drawer-bg" onClick={() => setConfirmDel(null)}>
          <div ref={delBox} className="card drawer" role="alertdialog" aria-modal="true" aria-label="אישור מחיקת מנוי" onClick={(e) => e.stopPropagation()} style={{ width: "min(520px, 92vw)" }}>
            <h3>למחוק את {confirmDel.subscription.label}?</h3>
            <p>המנוי יוסר מהרשימה, והמזהים שלו ({confirmDel.links.length}) יחזרו ל"ממתין לשיוך". הבקשות וההיסטוריה לא נמחקות.</p>
            <div className="row">
              <button className="btn danger" onClick={() => { const it = confirmDel; setConfirmDel(null); run(() => biz.deleteSubscription(it.subscription.id), "המנוי נמחק"); }}>מחק</button>
              <button className="btn" onClick={() => setConfirmDel(null)}>ביטול</button>
            </div>
          </div>
        </div>
      )}

      {confirmOff && (
        <div className="drawer-bg" onClick={() => setConfirmOff(null)}>
          <div ref={offBox} className="card drawer" role="alertdialog" aria-modal="true" aria-label="אישור כיבוי מנוי" onClick={(e) => e.stopPropagation()} style={{ width: "min(520px, 92vw)" }}>
            <h3>לכבות את {confirmOff.subscription.label}?</h3>
            <p>בקשות חדשות של המנוי הזה ייחסמו בערוצים: {confirmOff.power.enforced_channels.map((c) => channelHe[c] ?? c).join(", ") || "אין ערוץ נשלט כרגע"}. {confirmOff.power.running_managed ? `${confirmOff.power.running_managed} ריצות מנוהלות שלו ייעצרו.` : ""}</p>
            <p className="hint">בערוצים {confirmOff.power.monitor_only_channels.map((c) => channelHe[c] ?? c).join(", ")} יש ניטור בלבד, והם לא ייחסמו. מנויים אחרים ממשיכים לעבוד.</p>
            <div className="row">
              <button className="btn danger" onClick={() => power(confirmOff, false)}>כבה (OFF)</button>
              <button className="btn" autoFocus onClick={() => setConfirmOff(null)}>ביטול</button>
            </div>
          </div>
        </div>
      )}
    </div>
  );
}

function PendingList({ pending, items, onLink }: { pending: PendingAccount[]; items: SubItem[]; onLink: (subId: string, kind: string, value: string) => void }) {
  const paged = usePaged(pending, 74, 10);
  const [pick, setPick] = useState<Record<string, string>>({});
  return (
    <>
      <div className="fit" ref={paged.ref}>
        {pending.length === 0 && <Empty>כל הפעילות שזוהתה משויכת למנוי, או שעוד לא נאספה פעילות.</Empty>}
        {paged.slice.map((p) => {
          // no account and no e-mail (Grok Build, browser sites): link that provider's unnamed activity
          const kind = p.account_id ? "account_id" : p.email ? "email" : "provider";
          const value = (p.account_id ?? p.email ?? p.provider ?? "") as string;
          const provName = providerTab[p.provider ?? ""] ?? p.provider ?? "";
          // a bare account id is long and unreadable: provider + its first part, the whole id in the tooltip
          const name = p.email ? <Bidi>{p.email}</Bidi> : p.account_id ? <>חשבון <bdi>{provName}</bdi> · <bdi>{p.account_id.slice(0, 8)}</bdi></> : `פעילות ${provName} בלי שם חשבון`;
          const key = `${kind}:${value}`;
          const options = items.filter((i) => !p.provider || i.subscription.provider === p.provider);
          return (
            <div key={key} className="sub-card" style={{ marginBottom: 6 }}>
              <div className="row space">
                <span className="row" style={{ gap: 6, minWidth: 0 }}>{p.provider && <ProviderGlyph p={p.provider} size={16} />}<span className="label" title={p.email ?? p.account_id ?? undefined}>{name}</span></span>
                <span className="hint" style={{ margin: 0, whiteSpace: "nowrap" }}>{p.requests} בקשות</span>
              </div>
              <div className="mini-form">
                <select aria-label="בחר מנוי" value={pick[key] ?? ""} onChange={(e) => setPick({ ...pick, [key]: e.target.value })}>
                  <option value="">בחר מנוי…</option>
                  {options.map((i) => <option key={i.subscription.id} value={i.subscription.id}>{i.subscription.label}</option>)}
                </select>
                <button className="btn" disabled={!pick[key] || !value} onClick={() => onLink(pick[key], kind, value)}>שייך</button>
              </div>
            </div>
          );
        })}
      </div>
      <Pager page={paged.page} pages={paged.pages} label={`עמוד ${paged.page + 1} מתוך ${paged.pages}`} onPage={paged.setPage} />
    </>
  );
}
