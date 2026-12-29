// Reports: the internal one is the default, the customer's version is a choice, and only an approved file can be shared.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { biz, versionHe, type CustomerCheck, type HoursCheck, type ReportFile, type ReportPreview, type ReportRow, type ShareDraft } from "../bizApi";
import { ReportFileDialog } from "../components/ReportShare";
import { Clients } from "../pages/Clients";
import { amountOk, customerNotes } from "../pages/ReportsTab";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const row = (p: Partial<ReportRow> = {}): ReportRow => ({ id: 5, number: "GN-2026-0007", version: 1, kind: "summary", client_id: 1, project_id: 1, period_start: "2026-12-01", period_end: "2026-12-31", created_at: "2026-12-31T10:00:00Z", created_by: "owner", pdf_path: "x", note: null, format: 2, ...p });
const good: CustomerCheck = { total: "500", currency: "ILS", by_hand: false, total_missing: [], undecided_minutes: 0, ai_words: [] };
const match: HoursCheck = { state: "match", approved_minutes: 60, report_minutes: 60, difference_minutes: 0, missing: [], extra: [], pending_minutes: 0, newer_version: null };

describe("names and notes", () => {
  it("new reports are internal or for the customer, old ones keep their names", () => {
    expect([row({ kind: "full" }), row(), row({ kind: "full", format: 0 }), row({ format: undefined })].map(versionHe)).toEqual(["פנימי", "ללקוח", "מלא", "סיכום"]);
  });
  it("says why there is no total and which of his own words name a tool", () => {
    const o = { hours_per_task: true, dates: false, outcome: false, amounts: true, bank_balance: false, terms: true };
    expect(customerNotes(good, o)).toEqual([]);
    const n = customerNotes({ ...good, total: null, total_missing: ["undecided", "no_rate"], undecided_minutes: 90, ai_words: ["חיבור Claude"] }, o);
    expect(n[0]).toContain("1:30 שעות חריגה עוד בלי החלטת חיוב, יש שעות בלי תעריף");
    expect(n[1]).toContain("חיבור Claude");
    expect(customerNotes({ ...good, total: null, total_missing: ["no_rate"] }, { ...o, amounts: false })).toEqual([]);
  });
  it("a typed total is a plain positive number", () => {
    expect(["1250", "1250.5", "0"].every(amountOk)).toBe(true);
    expect(["-5", "1.234", "abc", "", "1e5"].some(amountOk)).toBe(false);
  });
});

describe("the reports screen", () => {
  const open = async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue(match);
    render(<Clients />);
    await screen.findAllByText("לקוח הדגמה בע״מ");
    fireEvent.change(screen.getByLabelText("לקוח"), { target: { value: "1" } });
    fireEvent.click(screen.getByRole("tab", { name: "דוחות" }));
    await screen.findByText(/GN-2026-0001/);
  };

  it("shows the internal report unless he asks for the customer's version", async () => {
    const preview = vi.spyOn(biz, "previewReport").mockResolvedValue({ html: "<p>x</p>", customer: good, hours: match });
    await open();
    fireEvent.click(screen.getByText("תצוגה מקדימה"));
    expect(await screen.findByText("תצוגה: דוח פנימי, לא לשליחה ללקוח")).toBeTruthy();
    expect(preview.mock.calls[0][1]).toBe("full");
    expect((screen.getByTitle("תצוגת דוח") as HTMLIFrameElement).getAttribute("sandbox")).toBe("");
    fireEvent.click(screen.getByRole("tab", { name: "ללקוח" }));
    expect(await screen.findByText("תצוגה: מה הלקוח רואה")).toBeTruthy();
    expect(preview.mock.calls[1][1]).toBe("summary");
    // the document has the whole window, and closing it gives the choice of version back to the form
    const view = screen.getByRole("dialog", { name: "תצוגה: מה הלקוח רואה" });
    fireEvent.click(within(view).getByText("סגירת התצוגה"));
    expect(screen.queryByTitle("תצוגת דוח")).toBeNull();
    expect(screen.getByRole("tab", { name: "ללקוח" }).getAttribute("aria-selected")).toBe("true");
  });

  it("a report that was issued opens without the choices of a new one", async () => {
    vi.spyOn(biz, "reportHtml").mockResolvedValue("<p>x</p>");
    await open();
    fireEvent.click(screen.getAllByText("הצגה")[0]);
    const view = within(await screen.findByRole("dialog", { name: /^דוח GN-2026-0001, גרסה 1/ }));
    expect(view.queryByRole("tab")).toBeNull();
    expect(view.queryByText("מה הלקוח רואה")).toBeNull();
  });

  it("one reading gives the document, the hours check and the notes, and the newest preview wins", async () => {
    const answers: ((x: ReportPreview) => void)[] = [];
    const preview = vi.spyOn(biz, "previewReport").mockImplementation(() => new Promise((r) => { answers.push(r); }));
    await open();
    fireEvent.click(screen.getByText("תצוגה מקדימה"));
    await waitFor(() => expect(answers).toHaveLength(1));
    expect(screen.getByText("מכין תצוגה…")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "ללקוח" }));
    await waitFor(() => expect(answers).toHaveLength(2));
    answers[1]({ html: "<p>new</p>", customer: { ...good, ai_words: ["חיבור GPT4"] }, hours: match });
    expect(await screen.findByText("תצוגה: מה הלקוח רואה")).toBeTruthy();
    answers[0]({ html: "<p>old</p>", customer: good, hours: null });
    await new Promise((r) => setTimeout(r, 10));
    expect(screen.getByTitle("תצוגת דוח").getAttribute("srcdoc")).toBe("<p>new</p>");
    expect(screen.getByText(/חיבור GPT4/)).toBeTruthy();
    expect(screen.getByText(/השעות בדוח תואמות/)).toBeTruthy();
    expect([preview.mock.calls.length, vi.mocked(biz.checkReportHours).mock.calls.length]).toEqual([2, 0]);
    // the hours check that did not work is said, and is no reason to hide the document
    fireEvent.click(screen.getByText("תצוגה מקדימה"));
    await waitFor(() => expect(answers).toHaveLength(3));
    answers[2]({ html: "<p>x</p>", customer: good, hours: null });
    expect(await screen.findByText(/לא ידוע אם השעות בדוח תואמות/)).toBeTruthy();
  });

  it("a name of an AI tool in the customer's version is asked about before the report is made", async () => {
    vi.spyOn(biz, "checkReportHours").mockResolvedValue(match);
    vi.spyOn(biz, "previewReport").mockResolvedValue({ html: "<p>x</p>", customer: { ...good, ai_words: ["חיבור GPT4"] }, hours: match });
    const issue = vi.spyOn(biz, "issueReport").mockResolvedValue({ number: "GN-2026-0009", version: 1 });
    await open();
    fireEvent.click(screen.getByText("הפקת דוח"));
    const d = within(await screen.findByRole("alertdialog"));
    d.getByText("חיבור GPT4");
    expect(issue).not.toHaveBeenCalled();
    fireEvent.click(d.getByText("הפקת הדוח בכל זאת"));
    await waitFor(() => expect(issue).toHaveBeenCalledTimes(1));
  });

  it("the choices for the customer are kept, and the typed total goes with this report only", async () => {
    const keep = vi.spyOn(biz, "setCustomerOptions").mockResolvedValue();
    const issue = vi.spyOn(biz, "issueReport").mockResolvedValue({ number: "GN-2026-0009", version: 1 });
    await open();
    fireEvent.click(screen.getByText("מה הלקוח רואה"));
    const d = within(await screen.findByRole("dialog", { name: "מה הלקוח רואה" }));
    fireEvent.click(d.getByLabelText("שעות ליד כל משימה"));
    fireEvent.change(d.getByLabelText(/סכום לתשלום/), { target: { value: "-3" } });
    expect((d.getByText("שמירת האפשרויות") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(d.getByLabelText(/סכום לתשלום/), { target: { value: "1,250.50" } });
    fireEvent.click(d.getByText("שמירת האפשרויות"));
    expect(keep).toHaveBeenCalledWith(expect.objectContaining({ hours_per_task: false }));
    expect(screen.getByText(/סכום ללקוח שהוקלד ביד/).textContent).toContain("1250.50 ₪");
    fireEvent.click(screen.getByText("הפקת דוח"));
    await waitFor(() => expect(issue).toHaveBeenCalled());
    expect(issue.mock.calls[0][0]).toMatchObject({ manual_total: { amount: "1250.50", currency: "ILS" }, customer: { hours_per_task: false }, logos: null });
    // another period: the typed total is gone
    fireEvent.change(screen.getByLabelText("סוף תקופה"), { target: { value: "2026-11-30" } });
    await waitFor(() => expect(screen.queryByText(/סכום ללקוח שהוקלד ביד/)).toBeNull());
  });

  it("a saved PDF opens the approval window", async () => {
    vi.spyOn(biz, "exportReportPdf").mockResolvedValue("C:/r.pdf");
    await open();
    fireEvent.click(screen.getByRole("button", { name: "PDF" }));
    expect(await screen.findByRole("dialog", { name: "קובץ הדוח" })).toBeTruthy();
  });
});

describe("approve and share", () => {
  let state: ReportFile;
  const draft: ShareDraft = { customer: true, phone: "050-1234567", email: "a@example.com", subject: "סיכום עבודה", text: "שלום" };
  beforeEach(() => {
    state = { file: "GN-2026-0007-v1.pdf", opened: false, approved: false };
    vi.spyOn(biz, "reportFile").mockImplementation(async () => ({ ...state }));
    vi.spyOn(biz, "openReportPdf").mockImplementation(async () => { state.opened = true; return { ...state }; });
    vi.spyOn(biz, "approveReportPdf").mockImplementation(async () => { state.approved = true; return { ...state }; });
  });
  const button = (name: string | RegExp) => screen.getByRole("button", { name }) as HTMLButtonElement;
  const open = async (r = row(), d = draft, check = vi.fn((go: () => void) => go())) => {
    vi.spyOn(biz, "shareDraft").mockResolvedValue(d);
    render(<ReportFileDialog row={r} check={check} onClose={() => {}} />);
    await screen.findByText(/קודם פותחים את ה־PDF/);
    return check;
  };
  const approve = async () => {
    fireEvent.click(button("פתיחת ה־PDF"));
    await screen.findByText(/הקובץ נפתח/);
    fireEvent.click(button("אישור הקובץ"));
    await screen.findByText(/הקובץ אושר/);
  };

  it("the order is open, approve, share; and the hours are checked before the share", async () => {
    const check = await open();
    expect([button("אישור הקובץ").disabled, button("שיתוף").disabled]).toEqual([true, true]);
    fireEvent.click(button("פתיחת ה־PDF"));
    await screen.findByText(/הקובץ נפתח/);
    expect([button("אישור הקובץ").disabled, button("שיתוף").disabled]).toEqual([false, true]);
    fireEvent.click(button("אישור הקובץ"));
    await waitFor(() => expect(button("שיתוף").disabled).toBe(false));
    expect(check).not.toHaveBeenCalled();
    fireEvent.click(button("שיתוף"));
    expect(check).toHaveBeenCalledTimes(1);
    expect(await screen.findByText(/האפליקציה לא שולחת כלום/)).toBeTruthy();
  });

  it("the hours check can hold the share back", async () => {
    await open(row(), draft, vi.fn());
    await approve();
    fireEvent.click(button("שיתוף"));
    expect(screen.queryByText(/האפליקציה לא שולחת/)).toBeNull();
    expect(biz.shareDraft).not.toHaveBeenCalled();
  });

  it("the customer's version: the phone is filled in, and one press prepares the chat", async () => {
    const share = vi.spyOn(biz, "shareReport").mockResolvedValue({ copied: true, opened: true, reason: null });
    await open();
    await approve();
    fireEvent.click(button("שיתוף"));
    expect((await screen.findByLabelText(/טלפון/) as HTMLInputElement).value).toBe("050-1234567");
    fireEvent.click(button(/פתיחת WhatsApp/));
    expect(await screen.findByText(/הקובץ הועתק/)).toBeTruthy();
    expect(share).toHaveBeenCalledWith({ id: 5, channel: "whatsapp", to: "050-1234567", subject: "סיכום עבודה", text: "שלום", internalOk: false });
  });

  it("the internal report: no recipient, a warning, and only the second press goes on", async () => {
    const share = vi.spyOn(biz, "shareReport").mockResolvedValue({ copied: false, opened: false, reason: "אין תוכנה" });
    await open(row({ kind: "full" }), { ...draft, customer: false, phone: null, email: null });
    await approve();
    fireEvent.click(button("שיתוף"));
    fireEvent.click(await screen.findByRole("tab", { name: "מייל" }));
    expect((screen.getByLabelText(/כתובת מייל/) as HTMLInputElement).value).toBe("");
    fireEvent.click(button("פתיחת טיוטת מייל"));
    expect(screen.getByRole("alert").textContent).toContain("זה הדוח הפנימי, עם עלויות");
    expect(share).not.toHaveBeenCalled();
    // a change after the warning asks again
    fireEvent.change(screen.getByLabelText(/כתובת מייל/), { target: { value: "b@example.com" } });
    expect(screen.queryByRole("alert")).toBeNull();
    fireEvent.click(button("פתיחת טיוטת מייל"));
    fireEvent.click(button("שיתוף הדוח הפנימי בכל זאת"));
    expect(await screen.findByText(/תוכנת המייל לא נפתחה: אין תוכנה/)).toBeTruthy();
    expect(share).toHaveBeenCalledWith(expect.objectContaining({ channel: "mail", to: "b@example.com", internalOk: true }));
    expect(button("פתיחת התיקייה")).toBeTruthy();
  });

  it("a refusal is shown and the file is read again", async () => {
    vi.mocked(biz.approveReportPdf).mockRejectedValue(new Error("invalid: הקובץ השתנה"));
    await open();
    fireEvent.click(button("פתיחת ה־PDF"));
    await screen.findByText(/הקובץ נפתח/);
    state.opened = false;
    fireEvent.click(button("אישור הקובץ"));
    expect((await screen.findByRole("alert")).textContent).toBe("הקובץ השתנה");
    await waitFor(() => expect(button("אישור הקובץ").disabled).toBe(true));
  });
});
