import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { applyAppearance, defaultAppearance, loadAppearance, saveAppearance } from "../appearance";
import { biz, hm } from "../bizApi";
import { Charts } from "../pages/Charts";
import { Clients } from "../pages/Clients";
import { Conversations } from "../pages/Conversations";
import { Subscriptions } from "../pages/Subscriptions";
import { AppearanceTab } from "../pages/SettingsExtra";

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
    fireEvent.click(await screen.findByRole("menuitem", { name: /פתח שיחה מקורית/ }));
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
    fireEvent.click(screen.getByRole("tab", { name: "דוחות ללקוח" }));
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

describe("charts", () => {
  it("has a table view and keeps unknown days as 'לא ידוע'", async () => {
    render(<Charts />);
    expect(await screen.findByRole("img")).toBeTruthy();
    fireEvent.click(screen.getByLabelText("הצג כטבלה"));
    expect((await screen.findAllByText("לא ידוע")).length).toBeGreaterThan(0);
  });
});

describe("appearance", () => {
  it("preview applies live, only Save persists, reset restores defaults", () => {
    render(<AppearanceTab say={() => {}} />);
    fireEvent.change(screen.getByLabelText("ערכת צבעים"), { target: { value: "dark" } });
    expect(document.documentElement.dataset.theme).toBe("dark");
    expect(loadAppearance().theme).toBe("light");
    fireEvent.click(screen.getByText("שמור"));
    expect(loadAppearance().theme).toBe("dark");
    saveAppearance(defaultAppearance);
    applyAppearance(defaultAppearance);
    expect(document.documentElement.dataset.theme).toBe("light");
  });
  it("bad stored values fall back to safe defaults", () => {
    localStorage.setItem("appearance", JSON.stringify({ size: 99, theme: "neon", font: "Comic" }));
    expect(loadAppearance()).toEqual({ ...defaultAppearance, size: 20 });
  });
});
