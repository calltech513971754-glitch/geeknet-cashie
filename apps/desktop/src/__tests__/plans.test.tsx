import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
import { agentQuota, DUET_CREDIT_END, DUET_DAY, DUET_WEEK } from "../components/AgentQuota";
import { accountTitle, lastRead, fitAccounts, fitWithAgents, pageHeight, ModelUsageLine, PlanUsage, tidyPlan, untilText, windowLabel } from "../components/PlanUsage";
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
    expect(accountTitle(base({ provider: "unknown" }))).toBe("חשבון acct-123…");
    expect(accountTitle(base({ provider: "openai" }))).toBe("ChatGPT · acct-123");
    expect(accountTitle(base({ provider: "google", account_id: null }))).toBe("Gemini · Antigravity");
    // the owner the user entered in Subscriptions replaces the raw id
    expect(accountTitle(base({ provider: "openai", owner_name: "joseph gpt" }))).toBe("ChatGPT · joseph gpt");
    expect(accountTitle(base({ provider: "google", account_id: null, owner_name: "joseph google" }))).toBe("Gemini · joseph google");
    expect(accountTitle(base({ provider: "xai", account_id: null, owner_name: null, owner_email: "j@example.com" }))).toBe("Grok · j@example.com");
    // an account the provider reported keeps its own e-mail
    expect(accountTitle(base({ account_label: "me@example.com", owner_name: "joseph" }))).toBe("me@example.com");
    const n = Date.now();
    expect(untilText(new Date(n + 10 * 60000).toISOString(), n)).toBe("בעוד 10 דק׳");
    expect(untilText(new Date(n + 3 * 86400000).toISOString(), n)).toBe("בעוד 3 ימים");
    expect(untilText(new Date(n - 1000).toISOString(), n)).toBe("עבר");
  });
});

describe("fits without scrolling", () => {
  const acc = (id: string, n: number) => base({ account_id: id, windows: Array.from({ length: n }, (_, i) => ({ window: `w${i}`, used_percentage: 1, remaining_percentage: 99, resets_at: null, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: "", tokens_in_window: null, requests_in_window: null, requests_without_tokens: null })) });
  const list = [acc("a", 3), acc("b", 3), acc("c", 2)];
  it("uses the roomy view when there is space, then compact, then pages; no subscription is lost", () => {
    expect(fitAccounts(list, { w: 700, h: 680 })).toMatchObject({ compact: false, cols: 1 });
    expect(fitAccounts(list, { w: 500, h: 460 })).toMatchObject({ compact: true });
    expect(fitAccounts(list, { w: 500, h: 460 }).pages).toHaveLength(1);
    const small = fitAccounts(list, { w: 300, h: 150 });
    expect(small.pages.map((p) => p.map((a) => a.account_id))).toEqual([["a"], ["b"], ["c"]]);
    expect(fitAccounts(list, { w: 1000, h: 250 })).toMatchObject({ cols: 3, pages: [{ length: 3 }] }); // all three at once instead of a second page
    expect(fitAccounts(list, null).pages).toEqual([list]);
  });
});

describe("weekly percent per model", () => {
  it("names the per-model window and tells the user to log in when Claude Code has no login", async () => {
    expect(windowLabel("seven_day:Fable")).toBe("שבועי (7 ימים) · Fable");
    expect(windowLabel("seven_day:Fable", true)).toBe("שבועי · Fable");
    expect(windowLabel("codex_primary")).toBe("מכסה");
    expect(windowLabel("codex_primary", true, { observed_at: "2026-12-18T13:17:00Z", resets_at: "2027-01-17T13:17:00Z" })).toBe("חודשי");
    expect(windowLabel("five_hour:gemini-5h", true)).toBe("5 שעות · Gemini");
    expect(windowLabel("seven_day:3p-weekly", true)).toBe("שבועי · Claude/GPT");
    vi.spyOn(api, "claudeUsageState").mockResolvedValue({ state: "login_needed", auto: true });
    const refresh = vi.spyOn(api, "claudeUsageRefresh").mockResolvedValue({ state: "ok", at: "2026-12-13T05:00:00Z", windows: 3 });
    render(<ModelUsageLine />);
    // the header names the problem; the full instruction opens on click
    fireEvent.click(await screen.findByRole("button", { name: /נדרשת התחברות/ }));
    expect(screen.getByRole("dialog").textContent).toContain("הוספת חשבון Claude");
    fireEvent.click(screen.getByRole("button", { name: /רענן/ }));
    await waitFor(() => expect(refresh).toHaveBeenCalled());
    await waitFor(() => expect(screen.getByTestId("model-usage").textContent).toContain("מעודכן"));
    vi.restoreAllMocks();
  });

  it("a check that reached a model is shown as stopped, with a manual retry only", async () => {
    vi.spyOn(api, "claudeUsageState").mockResolvedValue({ state: "charged", auto: true });
    render(<ModelUsageLine />);
    fireEvent.click(await screen.findByRole("button", { name: /הבדיקה נעצרה/ }));
    expect(screen.getByRole("dialog").textContent).toContain("לא תרוץ שוב לבד");
    expect(screen.getByRole("button", { name: /נסה שוב/ })).toBeTruthy();
    vi.restoreAllMocks();
  });
});

describe("auto-update indicator", () => {
  it("checks every 30 minutes and shows checking, then last/next check time", async () => {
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
    expect(screen.getByTestId("update-chip").textContent).toMatch(/נבדק ב.* · שוב ב/);
    await act(async () => { vi.advanceTimersByTime(1800_000); });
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
    expect((screen.getByRole("button", { name: /עצירת כל הפעילות/ }) as HTMLButtonElement).disabled).toBe(true);
    vi.restoreAllMocks();
  });
});

describe("per-model split inside a plan window", () => {
  it("is labelled as our own count and keeps unknown models unknown", async () => {
    const { byModelText } = await import("../components/PlanUsage");
    const w = { window: "five_hour", used_percentage: 34, remaining_percentage: 66, resets_at: null, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: "", tokens_in_window: 10, requests_in_window: 2, requests_without_tokens: 0,
      by_model: [{ model: "claude-opus-x", tokens: 8, requests: 1, requests_without_tokens: 0, share_percentage: 80 }, { model: null, tokens: 2, requests: 1, requests_without_tokens: 0, share_percentage: 20 }] };
    expect(byModelText(w)).toBe("לפי מודל (ספירה כאן): claude-opus-x 80%, לא ידוע 20%");
    expect(byModelText({ ...w, by_model: [] })).toBeNull();
    expect(byModelText({ ...w, by_model: undefined })).toBeNull();
  });
});

describe("Antigravity quota rows", () => {
  const w = (window: string, used: number, observed_at: string) => ({ window, used_percentage: used, remaining_percentage: 100 - used, resets_at: null as string | null, reset_since_report: false, used_usd: null, limit_usd: null, observed_at, tokens_in_window: null, requests_in_window: null, requests_without_tokens: null });
  const now = "2026-12-20T06:26:00Z";
  const plan = (windows: ReturnType<typeof w>[]) => base({ provider: "google", account_id: null, windows });

  it("Claude/GPT through Antigravity appears only once it was used", () => {
    const g = w("five_hour:gemini-5h", 0, now);
    expect(tidyPlan(plan([g, w("five_hour:3p-5h", 0, now)])).windows).toEqual([g]);
    expect(tidyPlan(plan([g, w("five_hour:3p-5h", 1, now)])).windows).toHaveLength(2);
    expect(tidyPlan(plan([g, { ...w("five_hour:3p-5h", 0, now), resets_at: "2026-12-20T11:00:00Z" }])).windows).toHaveLength(2);
    // unknown is not "unused"
    expect(tidyPlan(plan([g, { ...w("five_hour:3p-5h", 0, now), used_percentage: null as unknown as number }])).windows).toHaveLength(2);
  });

  it("one row per bucket (newest reading), Gemini first", () => {
    const p = plan([w("five_hour:3p-5h", 3, now), w("five_hour:gemini-5h", 2, now), w("five_hour:gemini_5h", 9, "2026-12-19T15:39:58Z"), w("seven_day:3p-weekly", 4, now), w("seven_day:gemini-weekly", 1, now)]);
    expect(tidyPlan(p).windows.map((x) => [x.window, x.used_percentage])).toEqual([["five_hour:gemini-5h", 2], ["seven_day:gemini-weekly", 1], ["five_hour:3p-5h", 3], ["seven_day:3p-weekly", 4]]);
    render(<PlanUsage provider="google" plans={[p]} />);
    expect(screen.queryByTestId("plan-five_hour:gemini_5h")).toBeNull();
  });

  it("never hides a different bucket or touches another provider", () => {
    expect(tidyPlan(plan([w("five_hour:gemini-pro-5h", 1, now), w("five_hour:gemini-flash-5h", 2, now)])).windows).toHaveLength(2);
    const codex = base({ provider: "openai", windows: [w("codex_primary", 1, now), w("codex_secondary", 2, now)] });
    expect(tidyPlan(codex)).toBe(codex);
  });
});

describe("Duet and Dot", () => {
  const win = (window: string) => ({ window, used_percentage: 40, remaining_percentage: 60, resets_at: null, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: "", tokens_in_window: null, requests_in_window: null, requests_without_tokens: null });
  it("shows the Ultra plan by its name", () => {
    render(<PlanUsage provider={null} plans={[base({ plan: "ultra", windows: [win("seven_day")] })]} />);
    expect(screen.getByText("Ultra")).toBeTruthy();
  });
  it("says where they are counted, and never gives them a number", () => {
    render(<PlanUsage provider={null} plans={[base({ plan: "max", windows: [win("seven_day")] }), base({ provider: "openai", plan: "plus", windows: [win("seven_day")] })]} />);
    const duet = screen.getByRole("button", { name: /Duet/ }), dot = screen.getByRole("button", { name: /Dot/ });
    expect(duet.textContent).toContain("לא ידוע");
    expect(dot.textContent).toContain("לא ידוע");
    expect(duet.textContent! + dot.textContent!).not.toMatch(/\d/);
    fireEvent.click(dot);
    expect(screen.getByRole("dialog").textContent).toContain("לא יורדת כרגע מהמכסה");
  });
  it("Duet's own meter: a row, the dollars and its own read time; a week that passed is not shown", () => {
    const at = new Date().toISOString(), later = new Date(Date.now() + 86400_000).toISOString();
    const duet = { ...win(DUET_WEEK), used_percentage: 61.1, used_usd: "305.50", limit_usd: "500.00", observed_at: at, resets_at: later };
    const day = { ...duet, window: DUET_DAY, used_percentage: 6.1, used_usd: "4.50", limit_usd: "75.00" };
    const old = { ...win("seven_day"), observed_at: "2026-12-01T10:00:00Z" };
    const a = tidyPlan(base({ windows: [day, duet, old] }));
    expect(a.windows.map((w) => w.window)).toEqual(["seven_day", DUET_WEEK]);
    expect(lastRead(a)).toBe(old.observed_at); // a fresh page does not make Claude Code's old numbers look fresh
    render(<PlanUsage provider={null} plans={[base({ windows: [day, duet, old] })]} />);
    expect(screen.getByTestId(`plan-${DUET_WEEK}`).textContent).toContain("61%");
    const line = screen.getByRole("button", { name: /Duet/ });
    expect(line.textContent).toContain("$305.50 מתוך $500 · נקרא");
    fireEvent.click(line);
    expect(screen.getByRole("dialog").textContent).toContain("$4.50 / $75");
    const passed = tidyPlan(base({ windows: [old, { ...duet, used_percentage: null, reset_since_report: true }] }));
    expect(passed.windows).toHaveLength(1);
    expect(agentQuota(passed, DUET_CREDIT_END - 1)?.text).toContain("לא ידוע");
    expect(agentQuota(passed, DUET_CREDIT_END + 1)?.text).toBe("כלול באחוזים שלמעלה");
  });
  it("plans without the agent say so; an unknown plan does not; a reported quota replaces the line", () => {
    expect(agentQuota(base({ provider: "openai", plan: "free" }))?.text).toContain("לא כלול");
    expect(agentQuota(base({ provider: "openai", plan: null }))?.text).toContain("לא ידוע");
    expect(agentQuota(base({ provider: "openai", windows: [win("codex_primary:dots")] }))).toBeNull();
    expect(agentQuota(base({ plan: "enterprise" }))?.text).toContain("לא ידוע");
    expect(agentQuota(base({ provider: "google" }))).toBeNull();
  });
  it("never changes pages, columns or size of the cards: with no free line only the name shows", () => {
    const two = ["a", "b", "c"].map((id) => base({ account_id: id, windows: [win("five_hour"), win("seven_day")] }));
    const list = [...two, base({ provider: "openai", windows: [win("seven_day")] })];
    let shared = 0;
    for (let w = 200; w <= 1400; w += 60) for (let h = 120; h <= 900; h += 10) {
      const { inline, ...rest } = fitWithAgents(list, { w, h });
      expect(rest).toEqual(fitAccounts(list, { w, h }));
      if (inline) shared++;
      else for (const p of rest.pages) expect(pageHeight(p, rest.cols, rest.compact, true)).toBeLessThanOrEqual(h);
    }
    expect(shared).toBeGreaterThan(0);
    expect(fitWithAgents(list, { w: 1400, h: 900 }).inline).toBe(false);
  });
});
