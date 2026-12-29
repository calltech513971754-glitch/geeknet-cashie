// The filter by projects, tools, accounts and days, and the project summary with its choices by hand.
import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { biz, type ConversationCost, type CostRow, type ProjectCosts, type ProjectView } from "../bizApi";
import { Parts } from "../components/common";
import { ProjectSummary } from "../components/ProjectSummary";
import { Clients } from "../pages/Clients";
import { Conversations } from "../pages/Conversations";
import { Home } from "../pages/Home";
import { cellText, periodDays, periodText, rowName, shownColumns, sortRows, summaryTable, summaryText, valueUsd } from "../projectSum";
import { api } from "../api";
import { sources } from "./sources";

const first: ProjectView = { parts: ["tool", "account", "month", "conversation"], columns: ["requests", "tokens", "api_usd", "estimate_usd"], sort: "value" };
beforeEach(async () => { sessionStorage.clear(); await biz.saveProjectView(first); await biz.saveProjectRules(1, { include: [], exclude: [] }); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const row = (o: Partial<CostRow["sum"]>, more: Partial<ConversationCost> = {}): ConversationCost => ({
  key: "k", label: null, provider: null, api_ils: null, estimate_ils: null, choice: "auto", tool: null, account: null, accounts: 1, last_day: null,
  sum: { requests: 1, tokens: null, requests_without_tokens: 0, api_usd: null, estimate_usd: null, requests_without_cost: 0, ...o }, ...more,
});

describe("the numbers and words of the summary", () => {
  it("real money and the estimate become one figure only under its own name, with the two parts beside it", () => {
    expect(valueUsd(row({ api_usd: "1.10", estimate_usd: "2.25" }))).toBe("3.3500");
    expect(valueUsd(row({}))).toBeNull();
    expect(shownColumns({ ...first, columns: ["value_usd", "tokens"] })).toEqual(["tokens", "api_usd", "estimate_usd", "value_usd"]);
    for (const f of ["components/ProjectSummary.tsx", "projectSum.ts"]) expect(sources[f], f).not.toMatch(/סך הכול עלות|עלות כוללת/);
  });
  it("a client and a project are two names, each in its own direction", () => {
    const { container } = render(<Parts text="Example Ltd · מערכת תורים" />);
    expect([...container.querySelectorAll("bdi")].map((x) => x.textContent)).toEqual(["Example Ltd", "מערכת תורים"]);
    expect(container.textContent).toBe("Example Ltd · מערכת תורים");
  });
  it("project.css takes every colour and text size by name, and knows no left and right", () => {
    expect(sources["project.css"]).not.toMatch(/#[0-9a-f]{3}|rgba?\(|gradient|(?:left|right)\s*:|font-size:\s*(?!var|\s)/i);
  });
  it("an unknown is a word and never 0, on the screen and in the file", () => {
    for (const plain of [false, true]) {
      expect(cellText(row({ requests_without_cost: 1 }), "estimate_usd", plain)).toBe("לא ידוע");
      expect(cellText(row({}), "estimate_usd", plain)).toBe("אין");
      expect(cellText(row({}), "api_usd", plain)).toBe("אין");
      expect(cellText(row({ requests_without_cost: 1 }), "api_usd", plain)).toBe("לא ידוע"); // as in the printed report
      expect(cellText(row({ requests_without_cost: 1, estimate_usd: "3" }), "api_ils", plain)).toBe("לא ידוע");
      expect(cellText(row({}), "tokens", plain)).toBe("לא ידוע");
      expect(cellText(row({ requests: 0 }), "tokens", plain)).toBe("אין"); // chosen by hand, nothing in the period
      expect(cellText(row({ api_usd: "2" }), "api_ils", plain)).toBe("לא ידוע"); // a day without a rate
    }
    expect(cellText(row({ estimate_usd: "1234.5" }), "estimate_usd")).toBe("≈$1,234.50");
    expect(cellText(row({ estimate_usd: "1234.5" }), "estimate_usd", true)).toBe("1234.5");
    expect(cellText(row({ api_usd: "0.001" }), "api_usd")).toBe("<$0.01");
    expect(rowName("account", row({}, { provider: "openai" }))).toMatch(/חשבון לא ידוע$/);
    expect(rowName("task", row({}))).toBe("ללא משימה");
    expect(rowName("conversation", row({}, { key: "" }))).toBe("בקשות בלי שיחה");
  });
  it("periods are local days, also over the turn of the year", () => {
    const p = (kind: "month" | "last" | "all" | "custom", from = "", to = "") => ({ kind, from, to });
    expect(periodDays(p("month"), "2026-12-29")).toEqual({ from: "2026-12-01", to: "2026-12-29" });
    expect(periodDays(p("last"), "2027-01-05")).toEqual({ from: "2026-12-01", to: "2026-12-31" });
    expect(periodDays(p("last"), "2028-03-31")).toEqual({ from: "2028-02-01", to: "2028-02-29" });
    expect(periodDays(p("custom", "2026-02-02", "2026-02-01")).error).toBeTruthy();
    expect(periodText(p("custom", "2026-02-01"))).toBe("מ־1.2.2026");
  });
  it("sorts by value, keeps months in time order and what was taken out last; the text leaves it out and the file says so", () => {
    const rows = [row({ requests: 9, estimate_usd: "1" }, { key: "a", label: "A" }), row({ requests: 50, estimate_usd: "99" }, { key: "x", label: "X", choice: "removed" }), row({ requests: 2, api_usd: "5" }, { key: "b", label: "B" })];
    expect(sortRows("conversation", rows, "value").map((r) => r.key)).toEqual(["b", "a", "x"]);
    expect(sortRows("month", rows, "value")).toBe(rows);
    const c: ProjectCosts = { total: row({ requests: 11, api_usd: "5", estimate_usd: "1" }), by_tool: [], by_account: [], by_model: [], by_month: [], by_task: [], by_conversation: rows };
    const text = summaryText(["לקוח · אתר"], "כל התקופה", c, first);
    expect(text).toContain("עלות API אמיתית: $5.00");
    expect(text).toContain("שווי לפי מחירי API: ≈$6.00");
    expect(text).toContain("• B: בקשות 2, טוקנים לא ידוע, API אמיתי $5.00, אומדן אין");
    expect(text).not.toContain("• X");
    const t = summaryTable(["לקוח · אתר"], "כל התקופה", c, first);
    expect(t.rows).toHaveLength(4);
    expect(t.rows.every((r) => r.length === t.headers.length)).toBe(true);
    expect(t.rows[3]).toEqual(["לפי שיחה", "X", "", "לא ידוע", "לא ידוע", "הוצאה ביד, לא בסכום", "50", "לא ידוע", "אין", "99"]);
  });
});

describe("the filter of the conversations list", () => {
  const names = () => screen.getAllByTestId("conv-name").map((x) => x.textContent);
  it("several choices together, each a chip that can be removed, and one button that clears all", async () => {
    render(<Conversations />);
    await screen.findByLabelText("סימון לסכום: מסך תשלום חדש");
    expect(names()).toHaveLength(5);
    fireEvent.click(screen.getByRole("button", { name: "סינון" }));
    const box = screen.getByRole("dialog", { name: "סינון השיחות" });
    fireEvent.change(within(box).getByLabelText("חיפוש פרויקט או לקוח"), { target: { value: "תדמית" } });
    expect(within(box).queryByLabelText(/GeekNet_Cashier/)).toBeNull();
    fireEvent.click(await within(box).findByLabelText(/אתר תדמית/));
    // the third one belongs to it by its folder
    fireEvent.click(await within(box).findByText("הצגת השיחות (3)"));
    expect(names()).toContain("תסדר את בדיקות הקופה שנכשלות");
    expect(screen.getByText("לפי תיקייה")).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: "סינון (1)" }));
    fireEvent.click(await screen.findByLabelText(/^Codex/));
    await waitFor(() => expect(names()).toEqual(["מסך תשלום חדש"]));
    fireEvent.keyDown(window, { key: "Escape" });
    fireEvent.click(screen.getByLabelText("הסרה מהסינון: לקוח הדגמה בע״מ · אתר תדמית"));
    await waitFor(() => expect(names()).toHaveLength(2));
    fireEvent.click(screen.getByText("ניקוי הסינון"));
    await waitFor(() => expect(names()).toHaveLength(5));
    expect(screen.queryByRole("group", { name: "הסינון הפעיל" })).toBeNull();
  });
  it("'only this project' on a row, and a filter with no result says so and offers the way back", async () => {
    render(<Conversations />);
    fireEvent.click((await screen.findAllByLabelText(/^רק הפרויקט הזה: /))[0]);
    await waitFor(() => expect(names()).toHaveLength(3));
    expect(screen.queryByText("פרטי שיחה")).toBeNull();
    fireEvent.change(screen.getByLabelText("חיפוש שיחה"), { target: { value: "אין כזה" } });
    fireEvent.click(await screen.findByText("הצגת כל השיחות"));
    await waitFor(() => expect(names()).toHaveLength(5));
  });
  it("lists what the summary counts: added by hand is there, taken out by hand is not, and the row says so", async () => {
    await biz.saveProjectRules(1, { include: ["conv-5"], exclude: ["conv-2"] });
    render(<Conversations />);
    await screen.findByLabelText("סימון לסכום: מסך תשלום חדש");
    expect(screen.getByLabelText("סימון לסכום: מסך תשלום חדש").closest("tr")!.textContent).toContain("הוצאה ביד מהסיכום");
    const added = screen.getByLabelText("סימון לסכום: עדכון מסמך אפיון").closest("tr")!;
    expect(added.textContent).toContain("נוספה ביד לסיכום");
    fireEvent.click(within(added).getByLabelText(/^רק הפרויקט הזה: .*אתר תדמית/));
    await waitFor(() => expect(names()).toHaveLength(3));
    expect(names()).toContain("עדכון מסמך אפיון");
    expect(names()).not.toContain("מסך תשלום חדש");
    const c = await biz.projectCosts({ project_ids: [1], from: null, to: null });
    expect(c.by_conversation.filter((x) => x.choice !== "removed").map((x) => x.label).sort()).toEqual([...names()].sort());
  });
  it("marked conversations go to a project together", async () => {
    const assign = vi.spyOn(biz, "assignConversations").mockResolvedValue(2);
    render(<Conversations />);
    fireEvent.click(await screen.findByLabelText("סימון לסכום: עדכון מסמך אפיון"));
    fireEvent.click(screen.getByLabelText("סימון לסכום: מסך תשלום חדש"));
    fireEvent.click(screen.getByText("שיוך לפרויקט (2)"));
    const box = screen.getByRole("dialog", { name: "שיוך לפרויקט: 2 שיחות" });
    expect((within(box).getByText("שיוך השיחות") as HTMLButtonElement).disabled).toBe(true);
    fireEvent.change(within(box).getByRole("combobox"), { target: { value: "2" } });
    fireEvent.click(within(box).getByText("שיוך השיחות"));
    await screen.findByText(/2 שיחות: שויכו לפרויקט/);
    expect(assign).toHaveBeenCalledWith(["conv-5", "conv-2"], 2);
    expect(screen.queryByText(/ניקוי הסימון/)).toBeNull();
  });
  it("a slow answer to an older question does not replace the newer one", async () => {
    const real = biz.conversations;
    let release = () => {};
    vi.spyOn(biz, "conversations").mockImplementation((q) => (q.q === "slow" ? new Promise((r) => { release = () => r({ items: [], total: 0 }); }) : real(q)));
    render(<Conversations />);
    await screen.findByLabelText("סימון לסכום: מסך תשלום חדש");
    fireEvent.change(screen.getByLabelText("חיפוש שיחה"), { target: { value: "slow" } });
    fireEvent.change(screen.getByLabelText("חיפוש שיחה"), { target: { value: "" } });
    release();
    await new Promise((r) => setTimeout(r, 20));
    expect(names()).toHaveLength(5);
  });
});

describe("the activity table of the main screen", () => {
  it("shows only the chosen projects, says so, and goes back with one click", async () => {
    const list = vi.spyOn(api, "listRequests");
    render(<Home provider={null} refreshKey={0} go={() => {}} />);
    await screen.findAllByTestId("conv-name");
    fireEvent.click(screen.getByLabelText("סינון הפעילות לפי פרויקט"));
    fireEvent.click(await screen.findByLabelText(/GeekNet_Cashier/));
    fireEvent.click(screen.getByText("הצגת הפעילות"));
    await screen.findByText("אין פעילות בפרויקטים שנבחרו");
    expect(list.mock.lastCall![0]).toMatchObject({ project_ids: [2] });
    cleanup(); // another screen and back: still filtered
    render(<Home provider={null} refreshKey={0} go={() => {}} />);
    fireEvent.click(await screen.findByLabelText(/^ביטול הסינון: .*GeekNet_Cashier/));
    await screen.findAllByTestId("conv-name");
    expect(sessionStorage.getItem("homeProjects")).toBe("[]");
  });
});

describe("the project summary", () => {
  const open = async (ids = [1]) => { render(<ProjectSummary projects={ids} onClose={() => {}} />); await screen.findByTestId("ps-totals"); return screen.getByTestId("project-summary"); };
  const totals = () => screen.getByTestId("ps-totals").textContent;
  it("sums the project from its conversations and folders, real cost and estimate apart, with break-downs", async () => {
    const box = await open();
    expect(totals()).toBe("עלות API אמיתית$2.007.40 ₪אומדן לשימוש במנוי≈$4.00≈14.80 ₪שווי לפי מחירי API≈$6.00$2.00 אמיתי, ≈$4.00 אומדןטוקנים120.0Kבקשות48");
    expect(within(box).getByRole("region", { name: "לפי כלי" }).textContent).toContain("Claude Code32");
    expect(within(box).queryByRole("region", { name: "לפי מודל" })).toBeNull();
    expect(within(within(box).getByRole("region", { name: "לפי שיחה" })).getAllByRole("row")).toHaveLength(4);
  });
  it("break-downs and columns are chosen and remembered", async () => {
    const box = await open();
    fireEvent.click(screen.getByText("מה מציגים"));
    const tick = (name: string) => fireEvent.click(screen.getByLabelText(name, { selector: "input" }));
    ["לפי מודל", "לפי כלי", "בקשות", "שווי לפי מחירי API"].forEach(tick);
    expect(within(box).getByRole("region", { name: "לפי מודל" }).textContent).toContain("Sonnet 5.6");
    expect(within(box).queryByRole("region", { name: "לפי כלי" })).toBeNull();
    expect((screen.getByLabelText("אומדן", { selector: "input" }) as HTMLInputElement).disabled).toBe(true); // it stands beside the one figure
    cleanup();
    await open();
    expect(await screen.findByRole("region", { name: "לפי מודל" })).toBeTruthy();
    expect(within(screen.getByRole("region", { name: "לפי מודל" })).getAllByRole("columnheader").map((x) => x.textContent)).toEqual(["מודל", "טוקנים", "API אמיתי", "אומדן", "שווי לפי מחירי API"]);
  });
  it("a conversation is taken out and another added by hand, and the automatic choice comes back", async () => {
    await open();
    fireEvent.click(screen.getByLabelText("בתוך הסיכום: מסך תשלום חדש"));
    await waitFor(() => expect(totals()).toContain("עלות API אמיתיתאין"));
    const out = screen.getByLabelText("בתוך הסיכום: מסך תשלום חדש") as HTMLInputElement;
    expect(out.checked).toBe(false); // still in the list, to be put back
    expect(out.closest("tr")!.textContent).toContain("הוצאה ביד");
    fireEvent.click(screen.getByText("הוספת שיחה אחרת"));
    fireEvent.change(screen.getByLabelText(/חיפוש בכל השיחות/), { target: { value: "אפיון" } });
    fireEvent.click(await screen.findByLabelText("הוספה לסיכום: עדכון מסמך אפיון"));
    await screen.findByText("כבר בסיכום");
    expect(await biz.projectRules(1)).toEqual({ include: ["conv-5"], exclude: ["conv-2"] });
    expect(screen.getByTestId("ps-by-hand").textContent).toContain("נוספו ביד: 1 · הוצאו ביד: 1");
    fireEvent.click(screen.getByText("חזרה לבחירה האוטומטית"));
    fireEvent.click(screen.getByText("ביטול השינויים"));
    await waitFor(() => expect(screen.queryByTestId("ps-by-hand")).toBeNull());
    expect(await biz.projectRules(1)).toEqual({ include: [], exclude: [] });
    expect(totals()).toContain("$2.00");
  });
  it("folders from the activity are only suggested; a click assigns one and another takes it back", async () => {
    await open();
    fireEvent.click(screen.getByText("תיקיות"));
    const box = await screen.findByTestId("ps-folders");
    fireEvent.click(await within(box).findByLabelText("שיוך GeekNet One לפרויקט"));
    await screen.findByLabelText("בתוך הסיכום: עדכון מסמך אפיון");
    expect(totals()).toMatch(/בקשות95$/);
    expect(screen.getByText(/בקשות בלי מחיר ידוע: 22/)).toBeTruthy();
    fireEvent.click(await within(box).findByLabelText("ביטול השיוך של GeekNet One"));
    await waitFor(() => expect(screen.queryByLabelText("בתוך הסיכום: עדכון מסמך אפיון")).toBeNull());
  });
  it("with several projects it asks where a folder or a conversation goes", async () => {
    await open([1, 2]);
    expect(screen.getByText("סיכום 2 פרויקטים")).toBeTruthy();
    fireEvent.click(screen.getByText("תיקיות"));
    const box = await screen.findByTestId("ps-folders"), button = await within(box).findByLabelText("שיוך experiments לפרויקט") as HTMLButtonElement;
    expect(button.disabled).toBe(true);
    fireEvent.change(within(box).getByLabelText(/לאיזה פרויקט/), { target: { value: "2" } });
    expect(button.disabled).toBe(false);
  });
  it("another period never shows the numbers of the one before, and wrong days are explained", async () => {
    await open();
    const real = biz.projectCosts;
    vi.spyOn(biz, "projectCosts").mockImplementation((s) => (s.from ? new Promise(() => {}) : real(s)));
    fireEvent.change(screen.getByLabelText(/תקופה/), { target: { value: "last" } });
    expect(screen.queryByTestId("ps-totals")).toBeNull();
    expect(screen.getByText("טוען נתונים…", { exact: false })).toBeTruthy();
    fireEvent.change(screen.getByLabelText(/תקופה/), { target: { value: "custom" } });
    fireEvent.change(await screen.findByLabelText("מתאריך"), { target: { value: "2026-12-10" } });
    fireEvent.change(screen.getByLabelText("עד תאריך"), { target: { value: "2026-12-01" } });
    expect(screen.getByRole("alert").textContent).toContain("מוקדם");
  });
  it("a failure to count is told, with no numbers beside it", async () => {
    vi.spyOn(biz, "projectCosts").mockRejectedValue(new Error("busy"));
    render(<ProjectSummary projects={[1]} onClose={() => {}} />);
    expect((await screen.findByRole("alert")).textContent).toBe("busy");
    expect(screen.queryByTestId("ps-totals")).toBeNull();
    expect((screen.getByText("ייצוא לקובץ CSV") as HTMLButtonElement).disabled).toBe(true);
  });
  it("copies the text and sends the file the same table; a failure is told", async () => {
    const write = vi.fn().mockResolvedValue(undefined);
    vi.stubGlobal("navigator", Object.assign(Object.create(navigator), { clipboard: { writeText: write } }));
    const csv = vi.spyOn(biz, "exportProjectCsv").mockResolvedValue("C:\\Downloads\\x.csv");
    await open();
    await screen.findAllByText(/אתר תדמית/);
    fireEvent.click(screen.getByText("העתקה כטקסט"));
    await screen.findByText("הסיכום הועתק");
    expect(write.mock.calls[0][0]).toContain("סיכום פרויקט: לקוח הדגמה בע״מ · אתר תדמית");
    fireEvent.click(screen.getByText("ייצוא לקובץ CSV"));
    await screen.findByText(/הקובץ נשמר/);
    expect(csv.mock.calls[0][1][0].slice(0, 2)).toEqual(["סך הכול", "לקוח הדגמה בע״מ · אתר תדמית · כל התקופה"]);
    csv.mockRejectedValue(new Error("הדיסק מלא"));
    fireEvent.click(screen.getByText("ייצוא לקובץ CSV"));
    expect((await screen.findByRole("alert")).textContent).toBe("הדיסק מלא");
    vi.unstubAllGlobals();
  });
  it("opens from the client's project, and from the conversations with the filtered projects", async () => {
    render(<Clients />);
    fireEvent.click(await screen.findByLabelText("סיכום פרויקט: אתר תדמית"));
    await screen.findByTestId("ps-totals");
    fireEvent.click(screen.getByLabelText("סגירת הסיכום"));
    cleanup();
    render(<Conversations />);
    fireEvent.click(await screen.findByText("סיכום פרויקט"));
    expect(screen.getByText(/בוחרים פרויקט אחד או כמה/)).toBeTruthy();
    fireEvent.click(await within(screen.getByTestId("project-summary")).findByLabelText(/אתר תדמית/));
    await screen.findByTestId("ps-totals");
  });
});
