import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { biz, type GuardAlert } from "../bizApi";
import { LoopGuard, loadLoopSettings, saveLoopSettings, defaultLoopSettings } from "../components/LoopGuard";

const alert: GuardAlert = {
  id: 7, run_id: "run-9", subscription_id: "sub-a", reason: "repeated_request", mode: "enforce", created_at: new Date().toISOString(), deadline_at: new Date(Date.now() + 60000).toISOString(),
  state: "pending", decided_by: null, continue_until: null, outcome: null, seconds_left: 60,
  evidence: { label: "Claude Code", subscription_label: "Claude עבודה", conversation: "תיקון כפתור", client: "לקוח", project: "אתר", models: ["claude-x"], requests_in_window: 6, tokens_in_window: null,
    signals: [{ rule: "repeated_request", evidence_he: "אותה בקשה נשלחה 6 פעמים", evidence_en: "same x6" }], expected_action: "stop_run", sound: false },
};

beforeEach(() => { localStorage.clear(); vi.restoreAllMocks(); vi.spyOn(api, "focusMainWindow").mockResolvedValue(); });
afterEach(cleanup);

describe("loop guard", () => {
  it("defaults: 5 s siren, DND off; bad values are clamped", () => {
    expect(loadLoopSettings()).toEqual(defaultLoopSettings);
    localStorage.setItem("loopGuard", JSON.stringify({ sirenSecs: 999, autoStopSecs: -5 }));
    expect(loadLoopSettings().sirenSecs).toBe(60);
  });

  it("shows the backend alert with its full context and countdown; continue is sent to the backend", async () => {
    saveLoopSettings({ ...defaultLoopSettings, dnd: true });
    vi.spyOn(biz, "guardAlerts").mockResolvedValueOnce([alert]).mockResolvedValue([]);
    const dec = vi.spyOn(biz, "guardDecide").mockResolvedValue("continued");
    render(<LoopGuard pollMs={60000} />);
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText("אותה בקשה נשלחה 6 פעמים")).toBeTruthy();
    expect(screen.getByText(/Claude עבודה/)).toBeTruthy();
    expect(screen.getByText("תיקון כפתור")).toBeTruthy();
    expect(screen.getByText(/ייעצר אוטומטית בעוד 60 שניות/)).toBeTruthy();
    expect(screen.getByText(/לא ידוע/)).toBeTruthy(); // unknown tokens are not 0
    fireEvent.click(screen.getByText("זה בסדר, שימשיך"));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(dec).toHaveBeenCalledWith(7, "continue");
  });

  it("stop-now asks the backend to stop (the backend owns the deadline, not the window)", async () => {
    saveLoopSettings({ ...defaultLoopSettings, dnd: true });
    vi.spyOn(biz, "guardAlerts").mockResolvedValueOnce([alert]).mockResolvedValue([]);
    const dec = vi.spyOn(biz, "guardDecide").mockResolvedValue("stop_requested");
    const stop = vi.spyOn(api, "stopRunNow").mockResolvedValue("stopped_now");
    render(<LoopGuard pollMs={60000} />);
    await screen.findByRole("alertdialog");
    fireEvent.click(screen.getByText("עצירה מיידית"));
    await waitFor(() => expect(dec).toHaveBeenCalledWith(7, "stop_now"));
    expect(stop).not.toHaveBeenCalled();
  });

  it("monitor mode says it will not stop automatically", async () => {
    vi.spyOn(biz, "guardAlerts").mockResolvedValue([{ ...alert, mode: "monitor", evidence: { ...alert.evidence, expected_action: "notify_only" } }]);
    render(<LoopGuard pollMs={60000} />);
    expect(await screen.findByText(/ניטור בלבד/)).toBeTruthy();
  });
});

import { Guide } from "../pages/Guide";
describe("guide", () => {
  it("is available in Hebrew and English", () => {
    render(<Guide />);
    expect(screen.getByText("מדריך שימוש")).toBeTruthy();
    fireEvent.click(screen.getByText("English"));
    expect(screen.getByText("User guide")).toBeTruthy();
    expect(screen.getByText(/Agents and Stop now/)).toBeTruthy();
  });
});
