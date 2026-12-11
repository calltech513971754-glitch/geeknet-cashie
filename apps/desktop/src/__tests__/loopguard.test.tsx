import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { LoopGuard, loadLoopSettings, saveLoopSettings, defaultLoopSettings } from "../components/LoopGuard";

const hit = { run_id: "run-9", label: "Claude Code", provider: "anthropic", project: "P", signals: [{ rule: "repeated_request", evidence_he: "אותה בקשה נשלחה 6 פעמים", evidence_en: "same x6" }] };

beforeEach(() => { localStorage.clear(); vi.restoreAllMocks(); });
afterEach(cleanup);

describe("loop guard", () => {
  it("defaults: 5 s siren, 60 s auto-stop, DND off; bad values are clamped", () => {
    expect(loadLoopSettings()).toEqual(defaultLoopSettings);
    localStorage.setItem("loopGuard", JSON.stringify({ sirenSecs: 999, autoStopSecs: -5 }));
    const s = loadLoopSettings();
    expect(s.sirenSecs).toBe(60);
    expect(s.autoStopSecs).toBe(0);
  });

  it("popup offers stop-now and continue; continue dismisses and is audited", async () => {
    saveLoopSettings({ ...defaultLoopSettings, dnd: true, autoStopSecs: 0 });
    vi.spyOn(api, "loopCheck").mockResolvedValue([hit]);
    const dec = vi.spyOn(api, "loopDecision").mockResolvedValue();
    const stop = vi.spyOn(api, "stopRunNow").mockResolvedValue("stopped_now");
    render(<LoopGuard pollMs={60000} />);
    expect(await screen.findByRole("alertdialog")).toBeTruthy();
    expect(screen.getByText("אותה בקשה נשלחה 6 פעמים")).toBeTruthy();
    fireEvent.click(screen.getByText("זה בסדר, שימשיך"));
    await waitFor(() => expect(screen.queryByRole("alertdialog")).toBeNull());
    expect(dec).toHaveBeenCalledWith("run-9", "continue");
    expect(stop).not.toHaveBeenCalled();
  });

  it("stops the agent automatically when the countdown ends", async () => {
    saveLoopSettings({ ...defaultLoopSettings, dnd: true, autoStopSecs: 1 });
    vi.spyOn(api, "loopCheck").mockResolvedValue([hit]);
    const dec = vi.spyOn(api, "loopDecision").mockResolvedValue();
    const stop = vi.spyOn(api, "stopRunNow").mockResolvedValue("stopped_now");
    render(<LoopGuard pollMs={60000} />);
    await screen.findByRole("alertdialog");
    await waitFor(() => expect(stop).toHaveBeenCalledWith("run-9"), { timeout: 4000 });
    expect(dec).toHaveBeenCalledWith("run-9", "auto_stop");
  });

  it("stop-now button stops immediately", async () => {
    saveLoopSettings({ ...defaultLoopSettings, dnd: true, autoStopSecs: 0 });
    vi.spyOn(api, "loopCheck").mockResolvedValue([hit]);
    vi.spyOn(api, "loopDecision").mockResolvedValue();
    const stop = vi.spyOn(api, "stopRunNow").mockResolvedValue("stopped_now");
    render(<LoopGuard pollMs={60000} />);
    await screen.findByRole("alertdialog");
    fireEvent.click(screen.getByText("עצור מייד"));
    await waitFor(() => expect(stop).toHaveBeenCalledWith("run-9"));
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
