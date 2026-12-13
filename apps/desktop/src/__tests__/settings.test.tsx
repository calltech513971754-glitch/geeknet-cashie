import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { Settings } from "../pages/Settings";
import type { AppInfo } from "../types";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const info = {
  version: "0.0.0", os: "windows", arch: "x86_64", machine: "pc", demo: false, preview: false, kill_switch: false, schema_version: 1, data_dir: "C:/data",
  collector: { running: true, addr: "127.0.0.1:47821", port: 47821, token_persisted: true, error: null }, collector_health: null,
  gateway: { running: true, port: 47822, error: null }, gateway_stats: null, updater_configured: true,
} as unknown as AppInfo;

function open() {
  vi.spyOn(api, "claudeTelemetryPlan").mockResolvedValue({ path: "p", exists: true, changed_keys: ["A"], conflicts: [], token_persisted: true });
  vi.spyOn(api, "codexTelemetryPlan").mockResolvedValue({ path: "c", changed: true, conflict: null, token_persisted: true } as never);
  vi.spyOn(api, "geminiTelemetryPlan").mockResolvedValue({ path: "g", exists: false, changed: true, conflict: null, token_persisted: true });
  vi.spyOn(api, "toolStatus").mockResolvedValue([
    { tool: "claude_code", state: "counted", observations: 3, last_at: "2026-12-13T04:00:00Z" },
    { tool: "codex", state: "waiting", observations: 0, last_at: null },
    { tool: "gemini_cli", state: "not_connected", observations: 0, last_at: null },
  ]);
  vi.spyOn(api, "getSessionNames").mockResolvedValue(true);
  render(<Settings info={info} reload={() => {}} />);
}

describe("settings", () => {
  it("long explanations open in a dialog and close with Escape", async () => {
    open();
    expect(screen.queryByText(/נכתבים רק בלוק env/)).toBeNull();
    fireEvent.click(await screen.findByLabelText(/מידע נוסף: Claude Code/));
    expect(within(screen.getByRole("dialog")).getByText(/נכתבים רק בלוק env/)).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.queryByRole("dialog")).toBeNull();
  });

  it("deletes history only after a second confirmation", async () => {
    const purge = vi.spyOn(api, "purge").mockResolvedValue(3 as never);
    open();
    fireEvent.click(screen.getByRole("tab", { name: "נתונים וגיבוי" }));
    fireEvent.click(screen.getByText("מחק…"));
    expect(purge).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("ביטול"));
    expect(screen.queryByText("כן, מחק לצמיתות")).toBeNull();
    fireEvent.click(screen.getByText("מחק…"));
    fireEvent.click(screen.getByText("כן, מחק לצמיתות"));
    await waitFor(() => expect(purge).toHaveBeenCalledWith(180));
    expect(purge).toHaveBeenCalledTimes(1);
  });

  it("changing the number of days cancels a pending confirmation", () => {
    open();
    fireEvent.click(screen.getByRole("tab", { name: "נתונים וגיבוי" }));
    fireEvent.click(screen.getByText("מחק…"));
    fireEvent.change(screen.getByDisplayValue("180"), { target: { value: "1" } });
    expect(screen.queryByText("כן, מחק לצמיתות")).toBeNull();
  });

  it("shows the real state of every tool and a Gemini CLI setup button", async () => {
    open();
    expect((await screen.findByTestId("tool-claude_code")).textContent).toBe("נספר");
    expect(screen.getByTestId("tool-codex").textContent).toBe("מחכה לנתונים");
    expect(screen.getByTestId("tool-gemini_cli").textContent).toBe("לא מחובר");
    const apply = vi.spyOn(api, "geminiTelemetryApply").mockResolvedValue({ backup: null, changed: true });
    const gem = screen.getByRole("heading", { name: "Gemini CLI" }).closest("section")!;
    fireEvent.click(within(gem).getByRole("button", { name: /הגדר/ }));
    await waitFor(() => expect(apply).toHaveBeenCalledWith(false));
  });
});
