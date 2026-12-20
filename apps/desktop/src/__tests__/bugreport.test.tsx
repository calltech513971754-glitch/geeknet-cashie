import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { noteError, recentErrors } from "../api";
import { BugReportCard } from "../components/BugReport";

afterEach(cleanup);

describe("bug report", () => {
  it("opens the dialog, needs a description, shows what is sent and sends", async () => {
    render(<BugReportCard />);
    fireEvent.click(screen.getByRole("button", { name: /דווח על תקלה/ }));
    expect(screen.getByRole("dialog", { name: "דיווח על תקלה" })).toBeTruthy();
    fireEvent.click(screen.getByRole("button", { name: /שלח דיווח/ }));
    expect((await screen.findByRole("alert")).textContent).toContain("כתוב קודם");
    fireEvent.click(screen.getByRole("button", { name: "מה נשלח?" }));
    const box = await screen.findByRole("dialog", { name: "מה נשלח" });
    expect(box.textContent).toContain("Windows: לא ידוע");
    fireEvent.click(within(box).getByRole("button", { name: "סגור" }));
    fireEvent.change(screen.getByLabelText("מה קרה?"), { target: { value: "הכפתור לא עובד" } });
    fireEvent.click(screen.getByRole("button", { name: /שלח דיווח/ }));
    await waitFor(() => expect(screen.getByTestId("bug-sent").textContent).toContain("Submit"));
  });

  it("keeps only the last 20 errors", () => {
    for (let i = 0; i < 25; i++) noteError("cmd", `e${i}`);
    const r = recentErrors();
    expect(r.length).toBe(20);
    expect(r[19]).toContain("e24");
  });
});
