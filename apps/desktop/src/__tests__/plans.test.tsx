import { cleanup, render, screen } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { accountTitle, PlanUsage, untilText } from "../components/PlanUsage";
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
