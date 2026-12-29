// Three things that protect the owner: the hours check before a report, the hour bank notice, the restore of a backup.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { biz, type Balance, type BackupCheck, type BackupInfo, type HoursCheck } from "../bizApi";
import { bankMessage } from "../components/BankNotice";
import { BackupRestore, RestoreNotice, size } from "../components/BackupRestore";
import { hoursLine } from "../components/ReportHours";
import { Clients } from "../pages/Clients";
import { Settings } from "../pages/Settings";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const check = (p: Partial<HoursCheck> = {}): HoursCheck => ({ state: "match", approved_minutes: 120, report_minutes: 120, difference_minutes: 0, missing: [], extra: [], pending_minutes: 0, newer_version: null, ...p });
const differs = check({
  state: "differ", approved_minutes: 180, report_minutes: 150, difference_minutes: -30,
  missing: [{ id: 7, work_date: "2026-12-05", project: "אתר", description: "תיקון טופס", minutes: 60, state: "approved" }],
  extra: [{ id: 3, work_date: "2026-12-02", project: "אתר", description: "ישן", minutes: 30, state: "superseded" }],
});

describe("hours check before a report goes out", () => {
  const open = async () => {
    render(<Clients />);
    await screen.findAllByText("לקוח הדגמה בע״מ");
    fireEvent.change(screen.getByLabelText("לקוח"), { target: { value: "1" } });
    fireEvent.click(screen.getByRole("tab", { name: "דוחות" }));
    await screen.findByText(/GN-2026-0001/);
  };

  it("equal hours: the PDF is saved at once, with one quiet line", async () => {
    const ask = vi.spyOn(biz, "checkReportHours").mockResolvedValue(check({ pending_minutes: 45 }));
    const pdf = vi.spyOn(biz, "exportReportPdf").mockResolvedValue("C:/r.pdf");
    await open();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    await waitFor(() => expect(pdf).toHaveBeenCalledWith(1));
    expect(ask).toHaveBeenCalledWith({ id: 1 });
    const line = screen.getByText(/השעות בדוח תואמות לשעות שאושרו: 2:00/);
    expect(line.className).toBe("hint");
    expect(line.textContent).toContain("0:45 ממתינות לאישור");
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("different hours: nothing is saved before he answers, and both numbers and the entries are shown", async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue(differs);
    const pdf = vi.spyOn(biz, "exportReportPdf").mockResolvedValue("C:/r.pdf");
    await open();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    const d = within(await screen.findByRole("alertdialog"));
    expect(d.getByText("3:00")).toBeTruthy();
    expect(d.getByText("2:30")).toBeTruthy();
    expect(d.getByText("חסרות בדוח").nextSibling?.textContent).toBe("0:30");
    expect(d.getByText("תיקון טופס")).toBeTruthy();
    expect(d.getByText("תוקנה אחרי הפקת הדוח")).toBeTruthy();
    expect(pdf).not.toHaveBeenCalled();
    fireEvent.click(d.getByText("ביטול"));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    expect(pdf).not.toHaveBeenCalled();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    fireEvent.click(await screen.findByText("שמירת PDF בכל זאת"));
    await waitFor(() => expect(pdf).toHaveBeenCalledTimes(1));
  });

  it("the fix of an issued report is a new version, and the old one is not exported", async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue(differs);
    const pdf = vi.spyOn(biz, "exportReportPdf").mockResolvedValue("x");
    const again = vi.spyOn(biz, "reissueReport").mockResolvedValue({ number: "GN-2026-0001", version: 2 });
    await open();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    fireEvent.click(await screen.findByText("הפקת גרסה מתוקנת"));
    expect(await screen.findByText(/הופקה גרסה 2 של דוח GN-2026-0001/)).toBeTruthy();
    expect(again).toHaveBeenCalledWith(1, null);
    expect(pdf).not.toHaveBeenCalled();
  });

  it("an old version points at the newer one instead of making another", async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue({ ...differs, newer_version: 3 });
    await open();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    expect(await screen.findByText(/כבר הופקה גרסה 3/)).toBeTruthy();
    expect(screen.queryByText("הפקת גרסה מתוקנת")).toBeNull();
  });

  it("issuing a report is checked too, and can lead to the hours", async () => {
    const ask = vi.spyOn(biz, "checkReportHours").mockResolvedValue(differs);
    const issue = vi.spyOn(biz, "issueReport").mockResolvedValue({ number: "GN-2026-0002", version: 1 });
    await open();
    fireEvent.click(screen.getByText("הפקת דוח"));
    const d = within(await screen.findByRole("alertdialog"));
    expect(ask.mock.calls[0][0]).toMatchObject({ request: { client_id: 1 } });
    expect(d.getByText("הפקת הדוח בכל זאת")).toBeTruthy();
    fireEvent.click(d.getByText("מעבר לרשומות השעות"));
    expect(issue).not.toHaveBeenCalled();
    expect(screen.getByRole("tab", { name: "שעות ובנק שעות" }).getAttribute("aria-selected")).toBe("true");
  });

  it("two presses issue one report, and looking at the preview meanwhile does not cancel it", async () => {
    const wait: ((c: HoursCheck) => void)[] = [];
    vi.spyOn(biz, "checkReportHours").mockImplementation(() => new Promise((r) => { wait.push(r); }));
    const issue = vi.spyOn(biz, "issueReport").mockResolvedValue({ number: "GN-2026-0002", version: 1 });
    const preview = vi.spyOn(biz, "previewReport"); // its own hours check comes with the document
    await open();
    fireEvent.click(screen.getByText("הפקת דוח"));
    fireEvent.click(screen.getByText("הפקת דוח"));
    fireEvent.click(screen.getByText("תצוגה מקדימה"));
    await screen.findByTitle("תצוגת דוח");
    expect([wait.length, preview.mock.calls.length]).toEqual([2, 1]);
    wait.forEach((r) => r(check()));
    await waitFor(() => expect(issue).toHaveBeenCalledTimes(1));
    await screen.findByText(/הופק דוח GN-2026-0002/);
    expect(issue).toHaveBeenCalledTimes(1);
  });

  it("a check that failed is said as unknown and does not warn or stop", async () => {
    vi.spyOn(biz, "checkReportHours").mockRejectedValue(new Error("x"));
    const pdf = vi.spyOn(biz, "exportReportPdf").mockResolvedValue("C:/r.pdf");
    await open();
    fireEvent.click(screen.getByRole("button", { name: /PDF/ }));
    await waitFor(() => expect(pdf).toHaveBeenCalled());
    expect(screen.getByText(/לא ידוע אם השעות בדוח תואמות/)).toBeTruthy();
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("showing a report marks different hours with the details one click away", async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue({ ...differs, missing: null, extra: null });
    await open();
    fireEvent.click(screen.getByText("הצגה"));
    expect(await screen.findByText(/בדוח 2:30, אושרו 3:00/)).toBeTruthy();
    fireEvent.click(screen.getByText("הצגת ההבדלים"));
    expect(screen.getByText(/לא ידוע אילו רשומות שונות/)).toBeTruthy();
  });

  it("the line never turns a missing number into zero", () => {
    expect(hoursLine(check({ state: "unknown", approved_minutes: null, difference_minutes: null }))).toMatch(/לא ידוע.*בלי משך/);
    expect(hoursLine(check({ missing: null, extra: null }))).toMatch(/נבדק רק הסך/);
  });
});

describe("hour bank that is running out", () => {
  const bal = (p: Partial<Balance>): Balance => ({ contract_id: 1, purchased_minutes: 600, added_minutes: 0, deducted_minutes: 480, adjusted_minutes: 0, overage_minutes: 0, pending_minutes: 0, balance_minutes: 120, alert: true, left_percent: 20, level: "low", ...p });

  it("the draft holds the real numbers, greets a person and is signed by the business", () => {
    const low = bankMessage({ name: "לקוח א", contact: "דנה" }, { name: "בנק דצמבר" }, bal({}), "GeekNet");
    expect(low).toContain("שלום דנה,");
    expect(low).toContain("נותרו 2:00 שעות מתוך 10:00");
    expect(low.endsWith("GeekNet")).toBe(true);
    const empty = bankMessage({ name: "לקוח א", contact: "050-0000000" }, { name: "בנק דצמבר" }, bal({ balance_minutes: 0, level: "empty", overage_minutes: 90 }), null);
    expect(empty).toContain("שלום לקוח א,");
    expect(empty).toContain("10:00 השעות");
    expect(empty).toContain("עוד 1:30");
    expect(low + empty).not.toContain("!");
  });

  it("the client's screen shows it, and the draft can be edited and copied; nothing is sent", async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText: write } }));
    render(<Clients />);
    expect(await screen.findByText("בנק השעות נגמר")).toBeTruthy();
    fireEvent.click(screen.getByText("טיוטת הודעה ללקוח"));
    const box = await screen.findByLabelText("טקסט ההודעה") as HTMLTextAreaElement;
    await waitFor(() => expect(box.value).toContain("GeekNet"));
    expect(screen.getByText(/האפליקציה לא שולחת כלום/)).toBeTruthy();
    fireEvent.change(box, { target: { value: "נוסח שלי" } });
    fireEvent.click(screen.getByText("העתקת ההודעה"));
    expect(await screen.findByText(/ההודעה הועתקה/)).toBeTruthy();
    expect(write).toHaveBeenCalledWith("נוסח שלי");
    vi.unstubAllGlobals();
  });
});

describe("restore a backup", () => {
  const b = (n: number, p: Partial<BackupInfo> = {}): BackupInfo => ({ file: `cashier-${n}.sqlite`, kind: "manual", created_at: "2026-12-01T08:00:00Z", size_bytes: 2_500_000, ...p });
  const inside: BackupCheck = {
    info: b(1), backup: { schema_version: 8, requests: 10, clients: null, time_entries: 4, last_activity_at: null },
    now: { schema_version: 9, requests: 25, clients: 3, time_entries: 9, last_activity_at: "2026-12-20T08:00:00Z" },
  };
  beforeEach(() => { vi.spyOn(biz, "backups").mockResolvedValue([b(1), ...[2, 3, 4, 5, 6].map((n) => b(n, { kind: "before_update" }))]); });

  it("asks with both sides, restores only after a yes, and unknown is not zero", async () => {
    vi.spyOn(biz, "checkBackup").mockResolvedValue(inside);
    const go = vi.spyOn(biz, "restoreBackup").mockResolvedValue(undefined);
    render(<BackupRestore />);
    const first = await screen.findAllByText("שחזור…");
    expect(first.length).toBe(5);
    expect(screen.getByText("עמוד 1 מתוך 2")).toBeTruthy();
    fireEvent.click(first[0]);
    const d = within(await screen.findByRole("alertdialog"));
    expect(d.getByText(/כל הנתונים באפליקציה יוחלפו/)).toBeTruthy();
    expect(d.getByText("לקוחות").closest("tr")!.textContent).toBe("לקוחות3לא ידוע");
    expect(d.getByText(/נוצר בגרסה קודמת/)).toBeTruthy();
    expect(go).not.toHaveBeenCalled();
    fireEvent.click(d.getByText("ביטול"));
    expect(screen.queryByRole("alertdialog")).toBeNull();
    fireEvent.click(first[0]);
    fireEvent.click(await screen.findByText("שחזור והפעלה מחדש"));
    await waitFor(() => expect(go).toHaveBeenCalledWith("cashier-1.sqlite"));
    expect(go).toHaveBeenCalledTimes(1);
    // while the app is about to restart the question cannot be closed or pressed again
    expect((screen.getByText("מכין את הגיבוי…") as HTMLButtonElement).disabled).toBe(true);
  });

  it("a bad file is explained and never gets to the question", async () => {
    vi.spyOn(biz, "checkBackup").mockRejectedValue("הקובץ פגום ואי אפשר לשחזר ממנו. אפשר לבחור גיבוי אחר.");
    render(<BackupRestore />);
    fireEvent.click((await screen.findAllByText("שחזור…"))[0]);
    expect((await screen.findByRole("alert")).textContent).toMatch(/אי אפשר לשחזר.*פגום.*לבחור גיבוי אחר/);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("a restore that did not start says that today's data stayed", async () => {
    vi.spyOn(biz, "checkBackup").mockResolvedValue(inside);
    vi.spyOn(biz, "restoreBackup").mockRejectedValue("ריצות מנוהלות פעילות עכשיו: 1.");
    render(<BackupRestore />);
    fireEvent.click((await screen.findAllByText("שחזור…"))[0]);
    fireEvent.click(await screen.findByText("שחזור והפעלה מחדש"));
    expect((await screen.findByRole("alert")).textContent).toMatch(/נשארו כמו שהיו.*ריצות מנוהלות/);
  });

  it("after the restart the result waits until he closes it", async () => {
    vi.spyOn(biz, "restoreResult").mockResolvedValue({ ok: false, file: "x", created_at: null, at: "", safety_backup: null, error: "הקובץ פגום." });
    const seen = vi.spyOn(biz, "dismissRestoreResult").mockResolvedValue(undefined);
    render(<RestoreNotice />);
    const d = within(await screen.findByRole("alertdialog", { name: "השחזור לא בוצע" }));
    expect(d.getByText(/הנתונים הנוכחיים נשארו כמו שהיו.*הקובץ פגום/)).toBeTruthy();
    fireEvent.click(d.getByText("סגירה"));
    expect(seen).toHaveBeenCalledTimes(1);
    expect(screen.queryByRole("alertdialog")).toBeNull();
  });

  it("is in the settings, and a new backup shows up in its list", async () => {
    vi.spyOn(api, "backupNow").mockResolvedValue("C:/b.sqlite");
    render(<Settings info={null} reload={() => {}} />);
    fireEvent.click(screen.getByRole("tab", { name: "נתונים וגיבוי" }));
    expect(await screen.findByText("שחזור מגיבוי")).toBeTruthy();
    await waitFor(() => expect(biz.backups).toHaveBeenCalledTimes(1));
    fireEvent.click(screen.getByText("גיבוי עכשיו"));
    await waitFor(() => expect(biz.backups).toHaveBeenCalledTimes(2));
  });

  it("sizes read well", () => {
    expect([size(10), size(18_400_000), size(3 * 1024 ** 3)]).toEqual(["1 KB", "17.5 MB", "3.00 GB"]);
  });
});
