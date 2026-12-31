import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { noteError, recentErrors } from "../api";
import { BugReportDialog } from "../components/BugReport";
import { boxOf } from "../components/PictureMask";

afterEach(cleanup);

describe("bug report", () => {
  it("opens the dialog, needs a description, shows what is sent and sends", async () => {
    render(<BugReportDialog onClose={() => {}} />);
    expect(screen.getByRole("dialog", { name: "דיווח על תקלה" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /שליחת הדיווח/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("קודם צריך לכתוב");
    fireEvent.click(screen.getByRole("button", { name: "מה נשלח?" }));
    const box = await screen.findByRole("dialog", { name: "מה נשלח" });
    expect(box.textContent).toContain("Windows: לא ידוע");
    fireEvent.click(within(box).getByRole("button", { name: "סגירה" }));
    fireEvent.change(screen.getByLabelText("מה קרה?"), { target: { value: "הכפתור לא עובד" } });
    fireEvent.click(screen.getByRole("button", { name: /שליחת הדיווח/ }));
    await waitFor(() => expect(screen.getByTestId("bug-sent").textContent).toContain("GC-20261229-DEMO22"));
  });

  it("a dragged box stays inside the picture, from any corner; a click alone hides nothing", () => {
    expect(boxOf({ x: 0.5, y: 0.5 }, { x: 0.2, y: 1.4 })).toEqual({ x: 0.2, y: 0.5, w: 0.3, h: 0.5 });
    expect(boxOf({ x: 0.5, y: 0.5 }, { x: 0.501, y: 0.5 })).toBeNull();
  });

  it("keeps only the last 20 errors", () => {
    for (let i = 0; i < 25; i++) noteError("cmd", `e${i}`);
    const r = recentErrors();
    expect(r.length).toBe(20);
    expect(r[19]).toContain("e24");
  });
});
