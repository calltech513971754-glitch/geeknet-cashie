import { describe, expect, it } from "vitest";
import { groupBySession, groupTotals, type ConvInfo } from "../activityGroups";
import type { RequestRow } from "../types";

const row = (id: string, session: string | null, at: string, extra: Partial<RequestRow> = {}) =>
  ({ id, provider: "anthropic", session_id: session, first_seen_at: at, usage: { input_total: 10, output_total: 1 }, ...extra }) as RequestRow;
const conv = (o: Partial<ConvInfo> = {}): ConvInfo => ({ provider: "anthropic", source_session_id: "s1", requests: 1033, tokens_known: 159_080_000, created_at: "2026-12-11T08:00:00Z", ...o });
const two = groupBySession([row("b", "s1", "2026-12-18T14:00:00Z"), row("a", "s1", "2026-12-18T13:00:00Z")])[0];

describe("totals of a conversation line", () => {
  it("an older conversation shows its full totals and real start, not the loaded part", () => {
    expect(groupTotals(two, [conv()], false)).toEqual({ requests: 1033, tokens: { total: 159_080_000, partial: false }, start: "2026-12-11T08:00:00Z", full: true });
  });
  it("without a matching record it says that only the loaded requests were counted", () => {
    for (const convs of [[], [conv({ provider: "openai" })], [conv({ requests: 1 })]])
      expect(groupTotals(two, convs, false)).toMatchObject({ requests: 2, tokens: { total: 22 }, full: false });
  });
  it("is complete when every request was loaded", () => {
    expect(groupTotals(two, [], true)).toMatchObject({ requests: 2, start: "2026-12-18T13:00:00Z", full: true });
  });
  it("merged conversations are never shown as complete from one record", () => {
    const g = groupBySession([row("b", "s1", "2026-12-18T14:00:00Z", { group_key: "s1" }), row("a", "s2", "2026-12-18T13:00:00Z", { group_key: "s1" })])[0];
    expect(groupTotals(g, [conv()], false)).toMatchObject({ requests: 2, full: false });
  });
  it("unknown tokens stay unknown", () => {
    expect(groupTotals(two, [conv({ tokens_known: null })], false).tokens).toEqual({ total: null, partial: false });
  });
});
