import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import App from "../App";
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
    fireEvent.click(screen.getByText("gpt-demo"));
    expect(await screen.findByRole("dialog")).toBeTruthy();
    fireEvent.click(screen.getByText("סגור"));
    expect((await screen.findAllByRole("row")).length).toBe(rowsBefore);
  });
  it("unmanaged rows have a disabled control with a reason", async () => {
    render(<App />);
    const btns = await screen.findAllByText("אין שליטה");
    expect(btns.every((b) => (b as HTMLButtonElement).disabled && b.getAttribute("title"))).toBe(true);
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
