import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { approvedText, biz, hm, type TimeEntry, type WorkRow } from "../bizApi";
import { Charts } from "../pages/Charts";
import { Clients } from "../pages/Clients";
import { Conversations } from "../pages/Conversations";
import { Subscriptions } from "../pages/Subscriptions";

beforeEach(() => { localStorage.clear(); vi.restoreAllMocks(); });
afterEach(cleanup);

describe("helpers", () => {
  it("hours:minutes, unknown stays a dash", () => {
    expect(hm(780)).toBe("13:00");
    expect(hm(-45)).toBe("-0:45");
    expect(hm(null)).toBe("—");
  });
});

describe("subscriptions", () => {
  it("each subscription has its own power button; OFF asks first and names what is monitor-only", async () => {
    const setPower = vi.spyOn(biz, "setPower");
    render(<Subscriptions provider={null} />);
    await screen.findByTestId("sub-sub-a");
    const card = screen.getByTestId("sub-sub-a");
    fireEvent.click(within(card).getByRole("button", { name: /פועל, לחץ לכיבוי/ }));
    const dlg = await screen.findByRole("alertdialog", { name: "אישור כיבוי מנוי" });
    expect(within(dlg).getByText(/ניטור בלבד/)).toBeTruthy();
    expect(setPower).not.toHaveBeenCalled();
    fireEvent.click(within(dlg).getByText("כבה (OFF)"));
    await waitFor(() => expect(setPower).toHaveBeenCalledWith("sub-a", false, "כיבוי ידני"));
    // the other subscription is untouched
    expect(setPower).toHaveBeenCalledTimes(1);
  });

  it("unattributed activity waits for a manual link instead of a guess", async () => {
    render(<Subscriptions provider={null} />);
    expect(await screen.findByText(/ממתין לשיוך \(1\)/)).toBeTruthy();
    expect(screen.getByText("demo-c@example.com")).toBeTruthy();
  });
});

describe("conversations", () => {
  it("shows real names, never 'untitled', and a manual rename is sent", async () => {
    const rename = vi.spyOn(biz, "renameConversation").mockResolvedValue();
    render(<Conversations />);
    expect(await screen.findByText("הדגמה: תיקון כפתור ייצוא")).toBeTruthy();
    expect(screen.queryByText("שיחה ללא שם")).toBeNull();
    fireEvent.click(screen.getByText("מסך תשלום חדש"));
    const input = await screen.findByLabelText("שם ידני");
    fireEvent.change(input, { target: { value: "שם חדש" } });
    fireEvent.click(screen.getByText("שמור שם"));
    await waitFor(() => expect(rename).toHaveBeenCalledWith("conv-2", "שם חדש"));
  });

  it("what he types is not put back, also when he starts in the moment the details open", async () => {
    const rename = vi.spyOn(biz, "renameConversation").mockResolvedValue();
    render(<Conversations />);
    fireEvent.click(await screen.findByText("מסך תשלום חדש"));
    await new Promise<void>((done) => {
      const see = new MutationObserver(() => {
        const input = document.querySelector<HTMLInputElement>("[aria-label='שם ידני']");
        if (!input) return;
        see.disconnect();
        fireEvent.change(input, { target: { value: "שם חדש" } });
        done();
      });
      see.observe(document.body, { childList: true, subtree: true });
    });
    fireEvent.click(screen.getByText("שמור שם"));
    await waitFor(() => expect(rename).toHaveBeenCalledWith("conv-2", "שם חדש"));
    // another conversation shows its own name
    fireEvent.click(screen.getByText("הדגמה: תיקון כפתור ייצוא"));
    await waitFor(() => expect((screen.getByLabelText("שם ידני") as HTMLInputElement).value).not.toBe("שם חדש"));
  });

  it("double-click on a conversation name opens its window", async () => {
    const open = vi.spyOn(biz, "openConversation").mockResolvedValue(true);
    render(<Conversations />);
    // anywhere on the row, not only on the name
    fireEvent.doubleClick((await screen.findByText("מסך תשלום חדש")).closest("tr")!.lastElementChild!);
    await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
    expect(open.mock.calls[0][1]).toBeTruthy();
    expect(await screen.findByText("השיחה נפתחת…")).toBeTruthy();
  });

  it("right-click on a conversation name offers to open the original conversation", async () => {
    const open = vi.spyOn(biz, "openConversation").mockResolvedValue(true);
    render(<Conversations />);
    fireEvent.contextMenu(await screen.findByText("מסך תשלום חדש"));
    fireEvent.click(await screen.findByRole("menuitem", { name: /פתיחת השיחה המקורית/ }));
    await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
    expect(screen.queryByRole("menu")).toBeNull();
  });
});

describe("clients", () => {
  it("lists clients with bank balance and switches to work items, time and reports", async () => {
    render(<Clients />);
    expect((await screen.findAllByText("לקוח הדגמה בע״מ")).length).toBeGreaterThan(0);
    expect(screen.getByText(/יתרה 0:00/)).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "משימות" }));
    expect(await screen.findByText("טופס יצירת קשר")).toBeTruthy();
    expect(screen.getByText(/חריגה 3:00/)).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "שעות ובנק שעות" }));
    expect(await screen.findByText("ממתין לאישור")).toBeTruthy();
    fireEvent.click(screen.getByRole("tab", { name: "דוחות" }));
    expect(await screen.findByText(/GN-2026-0001/)).toBeTruthy();
  });

  it("a waiver without a reason is refused by the backend and the error is shown", async () => {
    vi.spyOn(biz, "decideBilling").mockRejectedValue(new Error("a waiver needs a reason"));
    render(<Clients />);
    await screen.findAllByText("לקוח הדגמה בע״מ");
    fireEvent.click(screen.getByRole("tab", { name: "משימות" }));
    fireEvent.click(await screen.findByText("טופס יצירת קשר"));
    fireEvent.change(await screen.findByLabelText("החלטה"), { target: { value: "overage_waived" } });
    fireEvent.click(screen.getByText("שמור החלטה"));
    expect(await screen.findByText(/a waiver needs a reason/)).toBeTruthy();
  });
});

describe("approving hours", () => {
  const entry = (p: Partial<TimeEntry>): TimeEntry => ({
    id: 3, project_id: 1, work_item_id: 2, user_name: "owner", source: "manual", started_at: null, ended_at: null, minutes: 60, work_date: "2026-12-10", description: null,
    state: "approved", approved_by: "owner", supersedes: null, deducted_minutes: 0, overage_minutes: 0, billable: true, ...p,
  });
  const openTime = async () => {
    render(<Clients />);
    await screen.findAllByText("לקוח הדגמה בע״מ");
    fireEvent.click(screen.getByRole("tab", { name: "שעות ובנק שעות" }));
  };

  it("the message says what the bank really gave", () => {
    expect(approvedText(entry({ deducted_minutes: 60 }))).toBe("אושר וירד מהבנק");
    expect(approvedText(entry({ deducted_minutes: 20, overage_minutes: 40 }))).toContain("0:20");
    expect(approvedText(entry({ overage_minutes: 60 }))).toContain("חריגה של 1:00");
    expect(approvedText(entry({}))).toContain("לא ירד מהבנק");
    expect(approvedText(entry({ billable: false }))).toContain("בלי חיוב");
  });

  it("an approval that deducted nothing is not announced as deducted", async () => {
    vi.spyOn(biz, "approveTime").mockResolvedValue(entry({}));
    await openTime();
    fireEvent.click(await screen.findByText("אשר"));
    expect(await screen.findByText(/אין בנק שעות שמכסה את התאריך/)).toBeTruthy();
    expect(screen.queryByText("אושר וירד מהבנק")).toBeNull();
  });

  it("overage without a task is marked undecided and can be put on a task", async () => {
    vi.spyOn(biz, "timeEntries").mockResolvedValue([entry({ id: 7, work_item_id: null, overage_minutes: 60 }), entry({ id: 8 })]);
    const link = vi.spyOn(biz, "setTimeItem").mockResolvedValue();
    await openTime();
    expect(await screen.findByText("חריגה 1:00 · להחלטה")).toBeTruthy();
    expect(screen.getByText("אושר · לא ירד מהבנק")).toBeTruthy();
    fireEvent.click(screen.getByText("שייך למשימה"));
    fireEvent.change(await screen.findByLabelText("משימה לשיוך"), { target: { value: "2" } });
    fireEvent.click(screen.getByText("שייך"));
    await waitFor(() => expect(link).toHaveBeenCalledWith(7, 2));
  });

  it("a task with a decision still shows newer overage as undecided", async () => {
    const [, w] = await biz.workItems(1, null);
    const row: WorkRow = { ...w, minutes: { worked: 120, deducted: 0, overage: 120, pending: 0, undecided: 60 }, decision: { decision: "overage_billed", billed_minutes: 60, waived_minutes: 0, approver: "owner", reason: null } };
    vi.spyOn(biz, "workItems").mockResolvedValue([row]);
    render(<Clients />);
    await screen.findAllByText("לקוח הדגמה בע״מ");
    fireEvent.click(screen.getByRole("tab", { name: "משימות" }));
    expect(await screen.findByText("ממתין להחלטה 1:00")).toBeTruthy();
    fireEvent.click(screen.getByText(row.item.title));
    expect(await screen.findByText(/לחיוב 1:00, ויתור 0:00/)).toBeTruthy();
  });
});

describe("charts", () => {
  it("has a table view and keeps unknown days as 'לא ידוע'", async () => {
    render(<Charts />);
    expect(await screen.findByRole("img")).toBeTruthy();
    fireEvent.click(screen.getByLabelText("הצג כטבלה"));
    expect((await screen.findAllByText("לא ידוע")).length).toBeGreaterThan(0);
  });
});
