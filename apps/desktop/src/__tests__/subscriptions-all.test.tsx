import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { monthCost, PlanUsage, readText } from "../components/PlanUsage";
import { dueAlerts, type Seen } from "../components/ResetAlerts";
import type { PlanAccountUsage } from "../types";

const now = Date.parse("2026-12-17T20:30:00Z");
const acc = (p: Partial<PlanAccountUsage> = {}): PlanAccountUsage => ({
  provider: "google", account_id: "antigravity-1", account_label: "me@example.com", organization_id: null, sessions: 1, last_session_name: "Refactor", source: "antigravity_cli_statusline",
  windows: [{ window: "seven_day:pro-weekly", used_percentage: 40, remaining_percentage: 60, resets_at: "2026-12-17T20:50:00Z", reset_since_report: false, used_usd: null, limit_usd: null, observed_at: "2026-12-17T20:22:00Z", tokens_in_window: 10, requests_in_window: 1, requests_without_tokens: 0, by_model: [] }],
  ...p,
});

describe("subscriptions and quotas", () => {
  it("says live with the read time, or when it was last read", () => {
    expect(readText(acc(), now)).toEqual({ live: true, text: expect.stringMatching(/^חי · נקרא בשעה \d\d:\d\d$/) });
    expect(readText(acc(), now + 3600_000)?.live).toBe(false);
    expect(readText(acc({ windows: [] }), now)).toBeNull();
  });

  it("adds extensions bought this month to the plan price", () => {
    const e = { monthly_price: "20", currency: "USD", extensions: [{ at: "2026-12-05T10:00:00Z", amount: "80", note: "Max" }, { at: "2026-11-05T10:00:00Z", amount: "50", note: null }] };
    expect(monthCost(e, new Date(now))).toEqual({ price: 20, ext: 80, total: 100, cur: "USD" });
    expect(monthCost(null, new Date(now))).toBeNull();
  });

  it("alerts once before a used quota resets, and after it only when a new reading shows the drop", () => {
    const seen: Seen = { shown: {}, last: {} };
    const run = (a: PlanAccountUsage, at: number) => { const r = dueAlerts([a], at, seen); r.forEach((x) => (seen.shown[x.key] = at)); return r.map((x) => x.title); };
    const read = (used: number | null, observed: string, resets: string) => acc({ windows: [{ ...acc().windows[0], used_percentage: used, observed_at: observed, resets_at: resets, reset_since_report: used == null }] });
    expect(run(acc(), now)).toEqual(["איפוס מכסה בקרוב"]);
    expect(run(acc(), now + 60_000)).toEqual([]);
    // the time passed, but nobody has read the quota since: it is not known that anything was reset
    const t = Date.parse("2026-12-17T20:51:00Z");
    expect(run(read(null, "2026-12-17T20:22:00Z", "2026-12-17T20:50:00Z"), t)).toEqual([]);
    const after = read(0, "2026-12-17T20:52:00Z", "2026-12-24T20:50:00Z");
    expect(run(after, t + 120_000)).toEqual(["המכסה התאפסה"]);
    expect(run(after, t + 180_000)).toEqual([]);
    // the maker reset it early
    run(read(60, "2026-12-19T10:00:00Z", "2026-12-24T20:50:00Z"), Date.parse("2026-12-19T10:00:00Z"));
    expect(run(read(2, "2026-12-20T10:00:00Z", "2026-12-27T09:00:00Z"), Date.parse("2026-12-20T10:01:00Z"))).toEqual(["המכסה התאפסה לפני הזמן"]);
    // barely used quota: no alert
    expect(dueAlerts([acc({ windows: [{ ...acc().windows[0], used_percentage: 5 }] })], now, { shown: {}, last: {} })).toEqual([]);
  });

  it("never alerts about an account that is not signed in on this computer", () => {
    expect(dueAlerts([acc({ connected: false })], now, { shown: {}, last: {} })).toEqual([]);
    expect(dueAlerts([acc({ connected: true })], now, { shown: {}, last: {} })).toHaveLength(1);
  });

  it("shows a card for every subscription, unknown ones with the reason", () => {
    vi.spyOn(Date, "now").mockReturnValue(now); // the fixture was read at 20:22; "live" must not depend on the wall clock
    render(<PlanUsage plans={[acc()]} provider={null} />);
    expect(screen.getAllByTestId("plan-account")).toHaveLength(1);
    const missing = screen.getAllByTestId("plan-missing").map((e) => e.textContent ?? "");
    expect(missing).toHaveLength(3);
    expect(missing.join(" ")).toMatch(/Grok/);
    expect(missing.join(" ")).toMatch(/לא ידוע/);
    expect(screen.getByTestId("plan-read").textContent).toMatch(/^חי · נקרא בשעה/);
    vi.restoreAllMocks();
  });
});
