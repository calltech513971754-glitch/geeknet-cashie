import { describe, expect, it } from "vitest";
import type { DayPoint } from "../bizApi";
import { weekLabel, weeklyPoints, weekStart, weeksFrom } from "../weekly";

const day = (d: string, inp: number | null, usd: string | null = null): DayPoint => ({
  day: d, requests: 1, has_activity: true, partial: false, input_tokens: inp, output_tokens: inp == null ? null : 1, cache_read_tokens: null, cache_write_tokens: null,
  reasoning_tokens: null, requests_without_tokens: inp == null ? 1 : 0, cost_usd: usd, requests_without_cost: usd == null ? 1 : 0, cost_ils: null, requests_without_rate: 0,
  human_minutes_approved: 0, human_minutes_pending: 0, ai_cumulative_secs: null, ai_wall_secs: null, requests_without_duration: 1,
});

describe("weekly history", () => {
  it("weeks start on Sunday", () => {
    expect(weekStart("2026-12-17")).toBe("2026-12-13"); // Thursday
    expect(weekStart("2026-12-13")).toBe("2026-12-13");
    expect(weekStart("2026-01-02")).toBe("2025-12-28");
    expect(weeksFrom("2026-12-17", 4)).toBe("2026-11-22");
    expect(weekLabel("2026-12-13")).toBe("13.12–19.12");
  });
  it("sums known values and keeps unknown as unknown", () => {
    const w = weeklyPoints([day("2026-12-14", 10, "0.5"), day("2026-12-13", null), day("2026-12-20", null)]);
    expect(w.map((x) => x.day)).toEqual(["2026-12-13", "2026-12-20"]);
    expect(w[0].input_tokens).toBe(10);
    expect(w[0].requests).toBe(2);
    expect(w[0].requests_without_tokens).toBe(1);
    expect(w[0].cost_usd).toBe("0.5");
    expect(w[1].input_tokens).toBeNull();
  });
});
