// Restore a backup from inside the app: the list, the question before it, and the result after the restart.
import { FolderOpen } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { biz, type BackupCheck, type BackupContents, type BackupInfo, type RestoreResult } from "../bizApi";
import { BizDialog } from "./BizDialog";
import { Card, Empty, Loading, Pager } from "./common";

const err = (e: unknown) => String(e).replace(/^Error:\s*/, "");
const kindHe: Record<BackupInfo["kind"], string> = { manual: "גיבוי ידני", before_update: "אוטומטי, לפני עדכון גרסה", before_restore: "אוטומטי, לפני שחזור", other: "קובץ שנוסף לתיקייה" };
const when = (t: string | null) => (t ? new Date(t).toLocaleString("he-IL", { day: "numeric", month: "numeric", year: "numeric", hour: "2-digit", minute: "2-digit" }) : "תאריך לא ידוע");
export const size = (b: number) => (b < 1024 * 1024 ? `${Math.max(1, Math.round(b / 1024))} KB` : b < 1024 ** 3 ? `${(b / 1024 / 1024).toFixed(1)} MB` : `${(b / 1024 ** 3).toFixed(2)} GB`);
const num = (n: number | null | undefined) => (n == null ? "לא ידוע" : n.toLocaleString("en-US"));
const PER_PAGE = 5;

/** `refresh`: any value that changes when a backup may have been added (the message of the settings page). */
export function BackupRestore({ refresh }: { refresh?: unknown }) {
  const [list, setList] = useState<BackupInfo[] | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [page, setPage] = useState(0);
  const [checking, setChecking] = useState<string | null>(null);
  const [ask, setAsk] = useState<BackupCheck | null>(null);
  const [restoring, setRestoring] = useState(false);
  const load = useCallback(() => { biz.backups().then((l) => { setList(l); setError((e) => (e?.startsWith("רשימת הגיבויים") ? null : e)); }).catch((e) => setError(`רשימת הגיבויים לא נטענה: ${err(e)}`)); }, []);
  // also when he comes back from the backups folder with a new file in it
  useEffect(() => { load(); window.addEventListener("focus", load); return () => window.removeEventListener("focus", load); }, [load, refresh]);
  const check = async (b: BackupInfo) => {
    setError(null); setChecking(b.file);
    try { setAsk(await biz.checkBackup(b.file)); } catch (e) { setError(`אי אפשר לשחזר מהגיבוי הזה. ${err(e)}`); }
    setChecking(null);
  };
  const restore = async (file: string) => {
    setRestoring(true);
    try { await biz.restoreBackup(file); } catch (e) {
      // on success the app restarts and this screen is gone
      setRestoring(false); setAsk(null); setError(`השחזור לא התחיל, והנתונים הנוכחיים נשארו כמו שהיו. ${err(e)}`);
    }
  };
  const pages = Math.max(1, Math.ceil((list?.length ?? 0) / PER_PAGE));
  const at = Math.min(page, pages - 1);
  return (
    <Card title="שחזור מגיבוי" className="biz-backups" extra={<button className="btn" onClick={() => biz.openBackupsFolder().catch((e) => setError(err(e)))}><FolderOpen size={14} aria-hidden /> פתיחת תיקיית הגיבויים</button>}>
      {error && <p className="err" role="alert">{error}</p>}
      {list == null ? (error ? null : <Loading />) : list.length === 0 ? <Empty>עוד אין גיבויים. לחיצה על "גיבוי עכשיו" יוצרת אחד.</Empty> : (
        <>
          <table>
            <thead><tr><th>תאריך</th><th>סוג</th><th>גודל</th><th style={{ width: 130 }}>פעולה</th></tr></thead>
            <tbody>{list.slice(at * PER_PAGE, (at + 1) * PER_PAGE).map((b) => (
              <tr key={b.file} title={b.file}>
                <td>{when(b.created_at)}</td><td>{kindHe[b.kind] ?? b.kind}</td><td><bdi className="ltr">{size(b.size_bytes)}</bdi></td>
                <td><button className="btn" disabled={checking != null} aria-label={`שחזור הגיבוי מ־${when(b.created_at)}`} onClick={() => check(b)}>{checking === b.file ? "בודק את הקובץ…" : "שחזור…"}</button></td>
              </tr>
            ))}</tbody>
          </table>
          <Pager page={at} pages={pages} label={`עמוד ${at + 1} מתוך ${pages}`} onPage={setPage} />
        </>
      )}
      <p className="hint">גיבוי ממקום אחר: מעתיקים את הקובץ (סיומת <bdi className="ltr">.sqlite</bdi>) לתיקיית הגיבויים, והוא יופיע ברשימה.</p>
      {ask && <Question ask={ask} busy={restoring} onRestore={() => restore(ask.info.file)} onClose={() => setAsk(null)} />}
    </Card>
  );
}

function Question({ ask, busy, onRestore, onClose }: { ask: BackupCheck; busy: boolean; onRestore: () => void; onClose: () => void }) {
  const { info, backup, now } = ask;
  const rows: [string, (c: BackupContents) => string][] = [
    ["לקוחות", (c) => num(c.clients)], ["רשומות זמן", (c) => num(c.time_entries)], ["בקשות AI", (c) => num(c.requests)],
    ["פעילות אחרונה", (c) => (c.last_activity_at ? when(c.last_activity_at) : "לא ידוע")],
  ];
  return (
    <BizDialog title={`לשחזר את הגיבוי מ־${when(info.created_at)}?`} role="alertdialog" onClose={busy ? undefined : onClose}>
      <p>כל הנתונים באפליקציה יוחלפו בנתונים של הגיבוי: לקוחות, שעות, דוחות, היסטוריית שימוש והגדרות. מה שנוסף אחרי הגיבוי לא יופיע.</p>
      <table>
        <thead><tr><th></th><th>עכשיו באפליקציה</th><th>בגיבוי</th></tr></thead>
        <tbody>{rows.map(([label, f]) => <tr key={label}><td>{label}</td><td>{now ? f(now) : "לא ידוע"}</td><td>{f(backup)}</td></tr>)}</tbody>
      </table>
      <ul>
        <li>לפני ההחלפה נשמר גיבוי של הנתונים הנוכחיים. הוא יופיע ברשימה, ואפשר לחזור אליו.</li>
        {now && backup.schema_version < now.schema_version && <li>הגיבוי נוצר בגרסה קודמת, והנתונים יותאמו לגרסה הזאת. קובץ הגיבוי עצמו לא ישתנה.</li>}
        <li>מפתחות API לא נמצאים בגיבוי ולא ישתנו.</li>
        <li>האפליקציה תיסגר ותיפתח מחדש.</li>
      </ul>
      <div className="actions">
        <button className="btn danger" disabled={busy} onClick={onRestore}>{busy ? "מכין את הגיבוי…" : "שחזור והפעלה מחדש"}</button>
        <button className="btn" autoFocus disabled={busy} onClick={onClose}>ביטול</button>
      </div>
    </BizDialog>
  );
}

/** After the restart: what happened. Stays until he closes it. */
export function RestoreNotice() {
  const [r, setR] = useState<RestoreResult | null>(null);
  useEffect(() => { biz.restoreResult().then(setR).catch(() => {}); }, []);
  if (!r) return null;
  const close = () => { setR(null); biz.dismissRestoreResult().catch(() => {}); };
  return (
    <BizDialog title={r.ok ? "הגיבוי שוחזר" : "השחזור לא בוצע"} role="alertdialog" onClose={close}>
      {r.ok
        ? <p>האפליקציה עובדת עכשיו עם הנתונים מ־{when(r.created_at)}.</p>
        : <p>הנתונים הנוכחיים נשארו כמו שהיו. {r.error ?? "הסיבה לא ידועה."}</p>}
      {r.ok && r.safety_backup && <p>הנתונים שהיו לפני השחזור נשמרו בקובץ <bdi className="ltr">{r.safety_backup}</bdi>. אפשר לחזור אליהם דרך הגדרות ← "נתונים וגיבוי".</p>}
      <div className="actions"><button className="btn primary" autoFocus onClick={close}>סגירה</button></div>
    </BizDialog>
  );
}
