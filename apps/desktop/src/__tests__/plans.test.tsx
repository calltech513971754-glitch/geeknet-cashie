import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { accountTitle, ModelUsageLine, PlanUsage, untilText, windowLabel } from "../components/PlanUsage";
import type { PlanAccountUsage } from "../types";

afterEach(cleanup);

const base = (over: Partial<PlanAccountUsage>): PlanAccountUsage => ({
  provider: "anthropic", account_id: "acct-1234567890", account_label: null, organization_id: null, sessions: 1, last_session_name: null, source: "claude_code_statusline", windows: [], ...over,
});

describe("subscription plans", () => {
  it("shows each subscription with % left, reset time and its last conversation", () => {
    const soon = new Date(Date.now() + 90 * 60000).toISOString();
    render(<PlanUsage provider={null} plans={[
      base({ account_label: "a@example.com", last_session_name: "תיקון ייצוא", windows: [{ window: "five_hour", used_percentage: 34, remaining_percentage: 66, resets_at: soon, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: soon, tokens_in_window: 55300, requests_in_window: 12, requests_without_tokens: 0 }] }),
      base({ account_id: null, windows: [{ window: "seven_day", used_percentage: null, remaining_percentage: null, resets_at: soon, reset_since_report: true, used_usd: null, limit_usd: null, observed_at: soon, tokens_in_window: null, requests_in_window: null, requests_without_tokens: null }] }),
    ]} />);
    expect(screen.getAllByTestId("plan-account")).toHaveLength(2);
    expect(screen.getByText("(2 מנויים)")).toBeTruthy();
    expect(screen.getByText("a@example.com")).toBeTruthy();
    expect(screen.getByText("תיקון ייצוא")).toBeTruthy();
    const five = screen.getByTestId("plan-five_hour");
    expect(five.textContent).toContain("34%");
    expect(five.textContent).toContain("66%");
    expect(five.textContent).toMatch(/בעוד 1:30 ש׳|בעוד 1:29 ש׳/);
    expect(five.textContent).toContain("55.3K");
    // after a reset the old value is not shown as current, and unknown is not 0
    const week = screen.getByTestId("plan-seven_day");
    expect(week.textContent).toContain("לא ידוע");
    expect(week.textContent).toContain("ממתין לנתון חדש");
    expect(week.textContent).not.toContain("0%");
  });

  it("empty state explains where the data comes from", () => {
    render(<PlanUsage provider={null} plans={[]} />);
    expect(screen.getByText(/Pro\/Max\/Ultra/)).toBeTruthy();
  });

  it("labels and relative times", () => {
    expect(accountTitle(base({}))).toBe("חשבון acct-123…");
    expect(accountTitle(base({ account_id: null }))).toBe("מנוי שעוד לא זוהה");
    const n = Date.now();
    expect(untilText(new Date(n + 10 * 60000).toISOString(), n)).toBe("בעוד 10 דק׳");
    expect(untilText(new Date(n + 3 * 86400000).toISOString(), n)).toBe("בעוד 3 ימים");
    expect(untilText(new Date(n - 1000).toISOString(), n)).toBe("עבר");
  });
});

describe("weekly percent per model", () => {
  it("names the per-model window and tells the user to log in when Claude Code has no login", async () => {
    expect(windowLabel("seven_day:Fable")).toBe("שבועי (7 ימים) · Fable");
    expect(windowLabel("seven_day:Fable", true)).toBe("שבועי · Fable");
    expect(windowLabel("codex_primary")).toBe("מכסה");
    vi.spyOn(api, "claudeUsageState").mockResolvedValue({ state: "login_needed", auto: true });
    const refresh = vi.spyOn(api, "claudeUsageRefresh").mockResolvedValue({ state: "ok", at: "2026-12-13T05:00:00Z", windows: 3 });
    render(<ModelUsageLine />);
    expect((await screen.findByTestId("model-usage")).textContent).toContain("claude auth login");
    fireEvent.click(screen.getByRole("button", { name: /רענן/ }));
    await waitFor(() => expect(refresh).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByTestId("model-usage").textContent).toContain("מעודכן"));
    vi.restoreAllMocks();
  });

  it("a check that reached a model is shown as stopped, with a manual retry only", async () => {
    vi.spyOn(api, "claudeUsageState").mockResolvedValue({ state: "charged", auto: true });
    render(<ModelUsageLine />);
    expect((await screen.findByTestId("model-usage")).textContent).toContain("לא תרוץ שוב לבד");
    expect(screen.getByRole("button", { name: /נסה שוב/ })).toBeTruthy();
    vi.restoreAllMocks();
  });
});

describe("auto-update indicator", () => {
  it("checks hourly and shows checking, then last/next check time", async () => {
    const { AutoUpdater } = await import("../components/AutoUpdater");
    const { act } = await import("@testing-library/react");
    vi.useFakeTimers();
    localStorage.removeItem("autoUpdate");
    let resolve: (v: { configured: boolean; available: boolean }) => void = () => {};
    const spy = vi.spyOn(api, "checkUpdate").mockImplementation(() => new Promise((r) => { resolve = r; }));
    render(<AutoUpdater info={{ updater_configured: true } as never} firstDelayMs={10} />);
    expect(screen.getByTestId("update-chip").textContent).toContain("בעוד רגע");
    await act(async () => { vi.advanceTimersByTime(20); });
    expect(screen.getByTestId("update-chip").textContent).toContain("בודק עדכונים");
    await act(async () => { resolve({ configured: true, available: false }); });
    expect(screen.getByTestId("update-chip").textContent).toMatch(/נבדק ב.* · הבאה ב/);
    await act(async () => { vi.advanceTimersByTime(3600_000); });
    expect(spy).toHaveBeenCalledTimes(2);
    vi.useRealTimers();
  });
});

describe("compact quota panel", () => {
  it("lists every Claude subscription and marks the others as unknown, never 0", async () => {
    const { MiniPanel } = await import("../components/MiniPanel");
    const soon = new Date(Date.now() + 30 * 60000).toISOString();
    vi.spyOn(api, "planUsage").mockResolvedValue([
      base({ account_label: "a@example.com", windows: [{ window: "five_hour", used_percentage: 46.6, remaining_percentage: 53.4, resets_at: soon, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: soon, tokens_in_window: 1, requests_in_window: 1, requests_without_tokens: 0 }] }),
      base({ account_id: "acct-b", account_label: "b@example.com", windows: [] }),
    ]);
    vi.spyOn(api, "summary").mockResolvedValue({ since: "", requests: 0, cost_known: null, requests_without_cost: 0, tokens_known: null, requests_without_tokens: 0, active_runs: 0, open_alerts: 0, by_provider: [] });
    vi.spyOn(api, "listRuns").mockResolvedValue([]);
    render(<MiniPanel />);
    expect(await screen.findByText("a@example.com")).toBeTruthy();
    expect(screen.getAllByTestId("mini-account")).toHaveLength(2);
    expect(screen.getByText("47%")).toBeTruthy();
    expect(screen.getByText(/בעוד 30 דק׳|בעוד 29 דק׳/)).toBeTruthy();
    expect(screen.getAllByText(/^מכסת מנוי: לא ידוע/)).toHaveLength(3);
    expect((screen.getByRole("button", { name: /עצור את כל הפעילות/ }) as HTMLButtonElement).disabled).toBe(true);
    vi.restoreAllMocks();
  });
});
