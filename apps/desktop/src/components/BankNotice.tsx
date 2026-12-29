// An hour bank that is running out: a note on the client's screen, and a draft message to edit and copy.
// The app sends nothing.
import { useEffect, useState } from "react";
import { biz, hm, type Balance, type Client, type Contract } from "../bizApi";
import { BizDialog } from "./BizDialog";

const total = (b: Balance) => b.purchased_minutes + b.added_minutes;

/** The draft, from the numbers of the bank only. */
export function bankMessage(client: Pick<Client, "name" | "contact">, bank: Pick<Contract, "name">, b: Balance, business: string | null): string {
  // the contact field may hold a phone or an e-mail: those are not a name to greet
  const who = client.contact && !/[\d@]/.test(client.contact) ? client.contact : client.name;
  const state = b.level === "empty"
    ? `כל ${hm(total(b))} השעות של "${bank.name}" נוצלו.${b.overage_minutes > 0 ? ` מעבר להן נרשמו עוד ${hm(b.overage_minutes)} שעות עבודה.` : ""}`
    : `ב"${bank.name}" נותרו ${hm(b.balance_minutes)} שעות מתוך ${hm(total(b))}.`;
  return [`שלום ${who},`, "", `עדכון על בנק השעות: ${state}`, "כדי שהעבודה תימשך בלי הפסקה, אפשר לחדש את הבנק או להוסיף לו שעות.", "כמה שעות להוסיף?", "", "תודה,", ...(business ? [business] : [])].join("\n");
}

export function BankNotice({ client, bank, balance }: { client?: Client; bank: Contract; balance?: Balance }) {
  const [open, setOpen] = useState(false);
  if (!balance?.level) return null;
  return (
    <span className="bank-notice">
      <span className={`badge ${balance.level === "empty" ? "bad" : "warn"}`} title={bank.name}>
        {balance.level === "empty" ? "בנק השעות נגמר" : `בנק השעות עומד להיגמר: נותרו ${balance.left_percent ?? "לא ידוע"}%`}
      </span>
      {client && client.kind !== "internal" && <button className="btn" onClick={() => setOpen(true)}>טיוטת הודעה ללקוח</button>}
      {open && client && <Draft client={client} bank={bank} balance={balance} onClose={() => setOpen(false)} />}
    </span>
  );
}

function Draft({ client, bank, balance, onClose }: { client: Client; bank: Contract; balance: Balance; onClose: () => void }) {
  const [text, setText] = useState<string | null>(null);
  const [note, setNote] = useState<string | null>(null);
  useEffect(() => {
    let live = true;
    // without the business name the draft is still good, only unsigned
    biz.getBranding().then((r) => r.branding.business_name, () => null).then((n) => { if (live) setText(bankMessage(client, bank, balance, n)); });
    return () => { live = false; };
  }, []); // eslint-disable-line react-hooks/exhaustive-deps
  const copy = async () => {
    try { await navigator.clipboard.writeText(text ?? ""); setNote("ההודעה הועתקה. אפשר להדביק אותה בוואטסאפ או במייל."); }
    catch { setNote("ההעתקה לא הצליחה. אפשר לסמן את הטקסט ולהעתיק עם Ctrl+C."); }
  };
  return (
    <BizDialog title={`טיוטת הודעה ל${client.name}`} onClose={onClose}>
      <p className="hint">האפליקציה לא שולחת כלום. אפשר לערוך כאן, להעתיק ולשלוח בעצמך.</p>
      <textarea aria-label="טקסט ההודעה" dir="rtl" disabled={text == null} value={text ?? "טוען…"} onChange={(e) => { setText(e.target.value); setNote(null); }} />
      {note && <p className="hint" role="status">{note}</p>}
      <div className="actions">
        <button className="btn primary" disabled={!text?.trim()} onClick={copy}>העתקת ההודעה</button>
        <button className="btn" onClick={onClose}>סגירה</button>
      </div>
    </BizDialog>
  );
}
