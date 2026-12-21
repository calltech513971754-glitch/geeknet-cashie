import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { biz } from "../bizApi";
import { money, modelLabel, tokens } from "../format";
import type { RequestRow } from "../types";

afterEach(cleanup);

describe("format", () => {
  it("missing money and tokens are dashes, not zero", () => {
    expect(money(null)).toBe("—");
    expect(tokens(null)).toBe("—");
    expect(money("0.0042")).toBe("$0.0042");
    expect(money("12.4")).toBe("$12.40");
  });
  it("Auto without reported model is labelled unknown", () => {
    const r = { model_reported: null, model_requested: null, model_displayed: "Auto" } as RequestRow;
    expect(modelLabel(r, "AUTO_UNKNOWN", "UNKNOWN")).toBe("AUTO_UNKNOWN");
    expect(modelLabel({ ...r, model_displayed: null } as RequestRow, "A", "UNKNOWN")).toBe("UNKNOWN");
  });
});

describe("app shell (browser preview backend)", () => {
  it("is RTL Hebrew, labels demo data, and opening details does not add rows", async () => {
    render(<App />);
    await waitFor(() => expect(screen.getAllByText(/נתוני דוגמה/).length).toBeGreaterThan(0));
    expect(document.documentElement.dir).toBe("rtl");
    const rowsBefore = (await screen.findAllByRole("row")).length;
    fireEvent.click(screen.getByText("gpt-demo", { selector: "td.c-model *" }));
    expect(await screen.findByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByText("סגור"));
    expect((await screen.findAllByRole("row")).length).toBe(rowsBefore);
  });
  it("unmanaged rows have a disabled control with a reason", async () => {
    render(<App />);
    const btns = (await screen.findAllByText("אין שליטה")).map((x) => x.closest("button"));
    expect(btns.every((b) => b?.disabled && b.getAttribute("title"))).toBe(true);
  });
  it("activity is paged by the window height instead of scrolled, and every row can be reached", async () => {
    const real = globalThis.ResizeObserver;
    globalThis.ResizeObserver = class { observe() {} unobserve() {} disconnect() {} } as never;
    const h = vi.spyOn(HTMLElement.prototype, "clientHeight", "get").mockReturnValue(34 + 44 * 4); // header + 4 rows
    try {
      render(<App />);
      const pager = await screen.findByRole("group", { name: "1–4 מתוך 7" });
      expect(screen.getAllByTitle(/^לחץ ל(פרטים|פירוט)/)).toHaveLength(4);
      fireEvent.click(within(pager).getByText("הבא"));
      expect(await screen.findByRole("group", { name: "5–7 מתוך 7" })).toBeTruthy();
      expect(screen.getAllByTitle("לחץ לפרטים")).toHaveLength(3);
    } finally { h.mockRestore(); globalThis.ResizeObserver = real; }
  });
  it("double-click anywhere on an activity row opens the conversation, without folding it, and a refusal is shown big", async () => {
    const open = vi.spyOn(biz, "openConversation").mockRejectedValue("שיחה באפליקציית Claude לשולחן העבודה: אין קישור");
    render(<App />);
    const group = await screen.findByTitle("לחץ לפירוט 3 הבקשות");
    fireEvent.click(group.querySelector("td")!);
    fireEvent.click(group.querySelector("td")!);
    fireEvent.doubleClick(group.querySelector("td")!);
    await waitFor(() => expect(open).toHaveBeenCalledTimes(1));
    expect((await screen.findByTestId("jump-msg")).textContent).toContain("אין קישור");
    await new Promise((r) => setTimeout(r, 300));
    expect(group.getAttribute("aria-expanded")).toBe("false");
    open.mockRestore();
  });

  it("rows of one session fold into one line that opens to its requests, and can be renamed", async () => {
    render(<App />);
    const group = await screen.findByTitle("לחץ לפירוט 3 הבקשות");
    expect(group.getAttribute("aria-expanded")).toBe("false");
    expect(within(group).getByText("claude-sonnet-demo +1", { selector: "td.c-model *" })).toBeTruthy();
    expect(within(group).getByTestId("conv-count").textContent).toContain("3 בקשות");
    expect(within(group).getByTitle("claude-sonnet-demo ×2, claude-haiku-demo")).toBeTruthy();
    fireEvent.click(group);
    expect(await screen.findByTitle("לחץ לסגירת הפירוט")).toBeTruthy();
    expect(screen.getAllByText(/↳ בקשה/)).toHaveLength(3);
    fireEvent.click(within(group).getByLabelText("שינוי שם ומיזוג שיחה"));
    fireEvent.change(await screen.findByLabelText("שם השיחה"), { target: { value: "שיחה שלי" } });
    fireEvent.change(screen.getByLabelText(/שם הפרויקט/), { target: { value: "פרויקט שלי" } });
    fireEvent.click(screen.getByText("שמור"));
    expect(await screen.findByText("שיחה שלי")).toBeTruthy();
    expect(screen.getAllByText("פרויקט שלי").length).toBeGreaterThan(0);
    // merge another conversation (a row without a session id) into it, then split again
    const lines = () => screen.getAllByRole("row").length;
    const before = lines();
    // another Claude conversation (a request without a session id) to merge in
    const gpt = screen.getAllByText("claude-haiku-demo").map((e) => e.closest("tr")!).find((tr) => !tr.className)!;
    fireEvent.click(within(gpt as HTMLElement).getByLabelText("שינוי שם ומיזוג שיחה"));
    fireEvent.change(await screen.findByLabelText(/מיזוג שיחות/), { target: { value: screen.getByText(/צרף אל: שיחה שלי/).getAttribute("value") } });
    fireEvent.click(screen.getByText("שמור"));
    expect(await screen.findByText("השיחות מוזגו לשורה אחת")).toBeTruthy();
    await waitFor(() => expect(lines()).toBe(before)); // one line less, one more request inside the open group
    expect(screen.getByText("· מוזג")).toBeTruthy();
  });
  it("switching to English flips direction to LTR", async () => {
    render(<App />);
    fireEvent.change(await screen.findByLabelText("Language"), { target: { value: "en" } });
    await waitFor(() => expect(document.documentElement.dir).toBe("ltr"));
    localStorage.clear();
  });
});

describe("budgets form", () => {
  it("explains why Add is disabled and enables it when filled", async () => {
    const { Budgets } = await import("../pages/Budgets");
    render(<Budgets />);
    const add = screen.getByText("הוסף") as HTMLButtonElement;
    expect(add.disabled).toBe(true);
    expect(screen.getByText(/כדי להוסיף חסר: שם לתקציב/)).toBeTruthy();
    fireEvent.change(screen.getByPlaceholderText("למשל: תקציב חודשי"), { target: { value: "חודשי" } });
    expect(add.disabled).toBe(false);
    expect(screen.queryByText(/כדי להוסיף חסר/)).toBeNull();
  });
});

describe("version chip in the top bar", () => {
  it("shows the installed version and a dot while an update waits (automatic install off)", async () => {
    const { AutoUpdater } = await import("../components/AutoUpdater");
    const { api } = await import("../api");
    localStorage.setItem("autoUpdate", "off");
    const check = vi.spyOn(api, "checkUpdate").mockResolvedValue({ configured: true, available: true, version: "9.9.9" });
    const install = vi.spyOn(api, "installUpdate").mockResolvedValue("ok");
    const seen: (string | null)[] = [];
    render(<AutoUpdater info={{ updater_configured: true } as never} firstDelayMs={0} everyMs={60_000} onPending={(v) => seen.push(v)} />);
    await waitFor(() => expect(seen).toEqual(["9.9.9"]));
    expect(check).toHaveBeenCalledTimes(1);
    expect(install).not.toHaveBeenCalled();
    localStorage.removeItem("autoUpdate");
  });
});
