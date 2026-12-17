import { describe, expect, it, vi } from "vitest";
import { render, screen } from "@testing-library/react";
import { monthCost, PlanUsage, readText } from "../components/PlanUsage";
import { dueAlerts } from "../components/ResetAlerts";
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

  it("alerts once before a used quota resets and once after", () => {
    const seen: Record<string, number> = {};
    const a = dueAlerts([acc()], now, seen);
    expect(a.map((x) => x.title)).toEqual(["איפוס מכסה בקרוב"]);
    a.forEach((x) => (seen[x.key] = now));
    expect(dueAlerts([acc()], now + 60_000, seen)).toEqual([]);
    const after = acc({ windows: [{ ...acc().windows[0], used_percentage: null, reset_since_report: true }] });
    const b = dueAlerts([after], Date.parse("2026-12-17T20:51:00Z"), seen);
    expect(b.map((x) => x.title)).toEqual(["המכסה התאפסה"]);
    // barely used quota: no alert
    expect(dueAlerts([acc({ windows: [{ ...acc().windows[0], used_percentage: 5 }] })], now, {})).toEqual([]);
  });

  it("shows a card for every subscription, unknown ones with the reason", () => {
    // the card reads the real clock: pin it to the fixture's time, or the test fails 15 min after 20:22 UTC
    vi.useFakeTimers({ toFake: ["Date"] });
    vi.setSystemTime(now);
    try {
      render(<PlanUsage plans={[acc()]} provider={null} />);
    } finally {
      vi.useRealTimers();
    }
    expect(screen.getAllByTestId("plan-account")).toHaveLength(1);
    const missing = screen.getAllByTestId("plan-missing").map((e) => e.textContent ?? "");
    expect(missing).toHaveLength(3);
    expect(missing.join(" ")).toMatch(/Grok Bot/);
    expect(missing.join(" ")).toMatch(/לא ידוע/);
    expect(screen.getByTestId("plan-read").textContent).toMatch(/^חי · נקרא בשעה/);
  });
});
