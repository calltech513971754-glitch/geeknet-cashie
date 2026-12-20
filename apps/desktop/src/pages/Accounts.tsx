import { KeyRound, Plug, Trash2 } from "lucide-react";
import { useEffect, useState, type ReactNode } from "react";
import { api } from "../api";
import { AccountStatus, Card, Empty, ProviderGlyph, SubTabs } from "../components/common";
import { Subscriptions } from "./Subscriptions";
import { Diagnostics } from "./Diagnostics";
import { providerTab } from "../i18n";
import { stamp } from "../format";
import type { Account } from "../types";

const kinds: Record<string, string> = {
  api: "חשבון API ופרויקט חיוב",
  admin: "הרשאת ניהול לקריאת usage/costs",
  subscription: "מנוי באתר/אפליקציה",
  cli: "כלי CLI (מאומת בנפרד)",
};
const allowedKinds: Record<string, string[]> = {
  anthropic: ["api", "admin", "cli", "subscription"],
  openai: ["api", "admin", "subscription"],
  google: ["api", "subscription"],
  xai: ["api", "subscription"],
};
const help: Record<string, string> = {
  api: "מפתח API נשמר רק במאגר האישורים של מערכת ההפעלה (Windows Credential Manager). בדיקת החיבור אינה קוראת למודל ואינה עולה כסף.",
  admin: "מפתח ניהולי נדרש רק לקריאת usage/עלויות ארגוניות. אל תשתמש בו אם מפתח רגיל מספיק.",
  subscription: "אין API רשמי לחשבונות מנוי. חיבור API אינו נותן גישה להיסטוריה או למכסה באתר. מידע יגיע רק מתוסף Chrome בעמודים מאושרים.",
  cli: "Claude Code מאומת אצלך בנפרד. החיבור מאומת כשמגיעה טלמטריה ל־collector (ראה הגדרות).",
};

export function Accounts({ provider }: { provider: string | null }) {
  const [tab, setTab] = useState<"subs" | "accounts" | "diag">("subs");
  const head = (
    <div className="page-head"><h2>חשבונות ומנויים</h2>
      <SubTabs label="חשבונות" value={tab} onChange={setTab} tabs={[["subs", "מנויים ושליטה (ON/OFF)"], ["accounts", "חשבונות API וחיבורים"], ["diag", "בדיקת חיבורים"]]} />
    </div>
  );
  if (tab === "subs") return <>{head}<Subscriptions provider={provider} /></>;
  if (tab === "diag") return <>{head}<Diagnostics /></>;
  return <AccountList provider={provider} head={head} />;
}

function AccountList({ provider, head }: { provider: string | null; head: ReactNode }) {
  const [list, setList] = useState<Account[]>([]);
  const [p, setP] = useState(provider ?? "anthropic");
  const [kind, setKind] = useState("api");
  const [name, setName] = useState("");
  const [keys, setKeys] = useState<Record<string, string>>({});
  const [msg, setMsg] = useState<Record<string, string>>({});
  const [err, setErr] = useState<string | null>(null);
  const load = () => api.listAccounts().then(setList).catch((e) => setErr(String(e)));
  useEffect(() => { load(); }, []);
  useEffect(() => { if (provider) setP(provider); }, [provider]);
  useEffect(() => { if (!allowedKinds[p].includes(kind)) setKind("api"); }, [p, kind]);

  const add = async () => {
    setErr(null);
    try { await api.addAccount(p, kind, name); setName(""); load(); } catch (e) { setErr(String(e)); }
  };
  const act = async (id: string, f: () => Promise<unknown>, ok: (r: unknown) => string) => {
    try { const r = await f(); setMsg({ ...msg, [id]: ok(r) }); } catch (e) { setMsg({ ...msg, [id]: "שגיאה: " + String(e) }); }
    load();
  };
  const shown = list.filter((a) => !provider || a.provider === provider);

  return (
    <>
      {head}
      <Card title="הוספת חשבון">
        <div className="form">
          <label>ספק
            <select value={p} onChange={(e) => setP(e.target.value)}>
              {Object.keys(providerTab).map((k) => <option key={k} value={k}>{providerTab[k]}</option>)}
            </select>
          </label>
          <label>סוג חשבון
            <select value={kind} onChange={(e) => setKind(e.target.value)}>
              {allowedKinds[p].map((k) => <option key={k} value={k}>{kinds[k]}</option>)}
            </select>
          </label>
          <label>שם תצוגה
            <input value={name} onChange={(e) => setName(e.target.value)} placeholder="למשל: עבודה, אישי" />
          </label>
          <button className="btn primary" onClick={add} disabled={!name.trim()}>הוסף</button>
        </div>
        <p className="hint">{help[kind]}</p>
        {err && <div className="err">{err}</div>}
      </Card>
      <Card className="fill" title={`חשבונות (${shown.length})`}>
        {shown.length === 0 && <Empty>אין חשבונות. חשבון אינו מוצג כמחובר עד שבדיקה אמיתית מצליחה.</Empty>}
        <div className="col">
          {shown.map((a) => (
            <div key={a.id} className="card" style={{ boxShadow: "none" }}>
              <div className="row space">
                <span className="row"><ProviderGlyph p={a.provider} /> <strong>{a.display_name}</strong> <span className="hint">{kinds[a.kind]}</span></span>
                <AccountStatus status={a.status} />
              </div>
              {(a.kind === "api" || a.kind === "admin") && (
                <div className="row" style={{ marginTop: 8 }}>
                  <input type="password" autoComplete="off" placeholder={a.key_fingerprint ? `שמור (${a.key_fingerprint}) — הזן להחלפה` : "הדבק מפתח API"} value={keys[a.id] ?? ""} onChange={(e) => setKeys({ ...keys, [a.id]: e.target.value })} className="ltr" style={{ flex: 1, minWidth: 220 }} aria-label="מפתח API" />
                  <button className="btn" disabled={!keys[a.id]} onClick={() => act(a.id, async () => { const fp = await api.setAccountKey(a.id, keys[a.id]); setKeys({ ...keys, [a.id]: "" }); return fp; }, (fp) => `נשמר במאגר האישורים (${fp}). לחץ "בדוק חיבור".`)}><KeyRound size={15} /> שמור מפתח</button>
                </div>
              )}
              <div className="row" style={{ marginTop: 8 }}>
                <button className="btn outline" onClick={() => act(a.id, () => api.testAccount(a.id), (r) => (r as { detail_he: string }).detail_he)}><Plug size={15} /> בדוק חיבור</button>
                {a.kind === "admin" && (a.provider === "anthropic" || a.provider === "openai") && (
                  <button className="btn outline" disabled={!a.key_ref} title={!a.key_ref ? "שמור קודם מפתח Admin" : "קריאת עלויות יומיות מהספק ל־30 הימים האחרונים, להשוואה בלבד"}
                    onClick={() => act(a.id, () => api.importBilling(a.id, 30), (r) => `יובאו ${(r as { periods: number }).periods} ימים מדוח הספק. ההשוואה במסך דוחות.`)}>ייבא חיוב (30 יום)</button>
                )}
                <button className="btn" onClick={() => act(a.id, () => api.disconnectAccount(a.id), () => "נותק והמפתח נמחק ממאגר האישורים")} disabled={a.status === "disconnected" && !a.key_ref}>נתק</button>
                <button className="btn danger" onClick={() => act(a.id, () => api.deleteAccount(a.id), () => "נמחק")}><Trash2 size={15} /> מחק</button>
                <span className="hint">{a.last_check_at ? `בדיקה אחרונה: ${stamp(a.last_check_at)}` : "טרם נבדק"}</span>
              </div>
              {(msg[a.id] || a.last_check_detail) && <div className="hint" role="status">{msg[a.id] ?? a.last_check_detail}</div>}
            </div>
          ))}
        </div>
      </Card>
    </>
  );
}
