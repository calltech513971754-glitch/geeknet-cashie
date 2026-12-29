// The check before a client's report goes out: the hours in the report against the hours approved today.
import { useState } from "react";
import { biz, hm, type CheckEntry, type HoursCheck, type ReportRequest } from "../bizApi";
import { BizDialog } from "./BizDialog";

/** Asks for the check. A check that failed is null: not known, which is never a warning. */
export const checkHours = (what: { id: number } | { request: ReportRequest }): Promise<HoursCheck | null> => biz.checkReportHours(what).catch(() => null);

/** One line about the check, with both numbers when they differ. */
export function hoursLine(c: HoursCheck | null): string {
  if (!c) return "לא ידוע אם השעות בדוח תואמות לשעות שאושרו: הבדיקה לא הצליחה.";
  const wait = c.pending_minutes > 0 ? ` עוד ${hm(c.pending_minutes)} ממתינות לאישור ולא נספרו.` : "";
  if (c.state === "unknown" || c.approved_minutes == null) return "לא ידוע אם השעות בדוח תואמות לשעות שאושרו: יש רשומה מאושרת בלי משך.";
  if (c.state === "match") {
    return c.missing == null
      ? `סך השעות בדוח תואם לשעות שאושרו: ${hm(c.report_minutes)}. הדוח הופק לפני שנשמרה בו רשימת הרשומות, ולכן נבדק רק הסך.${wait}`
      : `השעות בדוח תואמות לשעות שאושרו: ${hm(c.report_minutes)}.${wait}`;
  }
  return `השעות בדוח שונות מהשעות שאושרו: בדוח ${hm(c.report_minutes)}, אושרו ${hm(c.approved_minutes)}.${wait}`;
}

const extraWhy: Record<string, string> = { superseded: "תוקנה אחרי הפקת הדוח", void: "בוטלה", draft: "עוד לא אושרה", approved: "מחוץ לתקופה או לפרויקט של הדוח" };

function Entries({ title, rows, why }: { title: string; rows: CheckEntry[]; why: (e: CheckEntry) => string }) {
  if (!rows.length) return null;
  return (
    <div>
      <strong>{title} ({rows.length})</strong>
      <div className="table-wrap biz-entries">
        <table>
          <thead><tr><th>תאריך</th><th>פרויקט</th><th>תיאור</th><th>משך</th><th>מה קרה</th></tr></thead>
          <tbody>{rows.map((e) => (
            <tr key={e.id}><td className="ltr">{e.work_date || "לא ידוע"}</td><td>{e.project || "לא ידוע"}</td><td title={e.description ?? ""}>{e.description ?? "—"}</td><td className="ltr">{e.minutes == null ? "לא ידוע" : hm(e.minutes)}</td><td>{why(e)}</td></tr>
          ))}</tbody>
        </table>
      </div>
    </div>
  );
}

export type HoursQuestion = {
  check: HoursCheck;
  /** Go on knowingly. Not given when he only looks at the differences. */
  go?: { label: string; run: () => void };
  fix?: { label: string; run: () => void };
};

export function HoursDialog({ q, onClose }: { q: HoursQuestion; onClose: () => void }) {
  const { check: c, go, fix } = q;
  const d = c.difference_minutes;
  const then = (f: () => void) => () => { onClose(); f(); };
  return (
    <BizDialog title="השעות בדוח שונות מהשעות שאושרו" role="alertdialog" onClose={onClose}>
      <dl className="biz-figures">
        <div><dt>שעות שאושרו</dt><dd>{c.approved_minutes == null ? "לא ידוע" : hm(c.approved_minutes)}</dd></div>
        <div><dt>שעות בדוח</dt><dd>{hm(c.report_minutes)}</dd></div>
        <div><dt>{d == null || d === 0 ? "הפרש" : d < 0 ? "חסרות בדוח" : "עודפות בדוח"}</dt><dd>{d == null ? "לא ידוע" : hm(Math.abs(d))}</dd></div>
      </dl>
      {d === 0 && <p>סך השעות שווה, אבל הרשומות עצמן שונות.</p>}
      {c.missing == null || c.extra == null
        ? <p>לא ידוע אילו רשומות שונות: הדוח הופק לפני שנשמרה בו רשימת הרשומות.</p>
        : <>
            <Entries title="רשומות שאושרו ולא נמצאות בדוח" rows={c.missing} why={() => "אושרה, ולא נספרה בדוח"} />
            <Entries title="רשומות שנספרו בדוח ולא מאושרות עכשיו" rows={c.extra} why={(e) => extraWhy[e.state] ?? "לא ידוע"} />
          </>}
      {c.pending_minutes > 0 && <p className="hint">עוד {hm(c.pending_minutes)} בתקופה הזאת ממתינות לאישור ולא נספרו.</p>}
      {c.newer_version != null && <p>כבר הופקה גרסה {c.newer_version} של הדוח הזה. ייתכן שזו הגרסה שצריך לשלוח.</p>}
      <div className="actions">
        {fix && <button className="btn primary" autoFocus onClick={then(fix.run)}>{fix.label}</button>}
        {go && <button className="btn" onClick={then(go.run)}>{go.label}</button>}
        <button className="btn" onClick={onClose}>{go || fix ? "ביטול" : "סגירה"}</button>
      </div>
    </BizDialog>
  );
}

/** Under the form: quiet when the hours match, a visible note with the details when they differ. */
export function HoursNote({ check, fix }: { check: HoursCheck | null; fix?: HoursQuestion["fix"] }) {
  const [open, setOpen] = useState(false);
  if (check?.state !== "differ") return <p className="hint" role="status">{hoursLine(check)}</p>;
  return (
    <div className="hours-note" role="status">
      <span className="badge warn">{hoursLine(check)}</span>
      <button className="btn" onClick={() => setOpen(true)}>הצגת ההבדלים</button>
      {open && <HoursDialog q={{ check, fix }} onClose={() => setOpen(false)} />}
    </div>
  );
}
