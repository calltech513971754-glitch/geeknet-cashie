import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { SessionControl, controllable } from "../components/SessionControl";
import { activeFable, isFable } from "../components/FableWatch";
import type { RequestRow } from "../types";

afterEach(cleanup);

const row = (p: Partial<RequestRow>) => ({ provider: "anthropic", channel: "cli", session_id: "sess-1234-abcd", ...p }) as RequestRow;

describe("per-conversation control", () => {
  it("only Claude Code sessions are controllable; others say why not, with no buttons", () => {
    expect(controllable(row({}))).toBe(true);
    expect(controllable(row({ channel: "desktop" }))).toBe(true);
    expect(controllable(row({ channel: "browser" }))).toBe(false);
    expect(controllable(row({ provider: "openai" }))).toBe(false);
    expect(controllable(row({ session_id: null }))).toBe(false);
    render(<SessionControl r={row({ channel: "browser" })} />);
    expect(screen.getByText(/claude\.ai/)).toBeTruthy();
    expect(screen.queryByRole("button")).toBeNull();
  });

  it("pause, resume, clear old and hand off change the conversation's state", async () => {
    render(<SessionControl r={row({ session_id: "sess-pause-1" })} />);
    fireEvent.click(await screen.findByText("השהה"));
    expect(await screen.findByText("מושהית")).toBeTruthy();
    fireEvent.click(await screen.findByText("המשך"));
    await waitFor(() => expect(screen.queryByText("מושהית")).toBeNull());
    fireEvent.click(screen.getByText("קליר לישן"));
    expect(await screen.findByText("סגורה (קליר)")).toBeTruthy();
    fireEvent.click(await screen.findByText("בטל קליר"));
    await waitFor(() => expect(screen.queryByText("סגורה (קליר)")).toBeNull());
    fireEvent.click(screen.getByText("העבר לסוכן אחר"));
    expect(await screen.findByText(/סיכום ההעברה נשמר/)).toBeTruthy();
  });
});

describe("Fable watch", () => {
  const now = Date.parse("2026-12-17T19:00:00Z");
  const r = (p: Partial<RequestRow>) => ({ provider: "anthropic", channel: "cli", session_id: "s1", model_reported: "claude-fable-5-2", model_requested: null, model_displayed: null,
    last_seen_at: "2026-12-17T18:58:00Z", session_name: "Long chat", account_label: "a@b.c", account_id: "acc", usage: { input_total: 100, output_total: 10 }, ...p }) as unknown as RequestRow;
  it("groups recent Fable requests per conversation with subscription and name", () => {
    expect(isFable(r({}))).toBe(true);
    expect(isFable(r({ model_reported: "claude-sonnet-5-5" }))).toBe(false);
    const a = activeFable([r({}), r({ last_seen_at: "2026-12-17T18:59:00Z" }), r({ session_id: "old", last_seen_at: "2026-12-17T18:00:00Z" }), r({ session_id: "s2", model_reported: "claude-sonnet-5-5" })], now);
    expect(a.length).toBe(1);
    expect(a[0]).toMatchObject({ session_id: "s1", title: "Long chat", account: "a@b.c", tokens: 220, last: "2026-12-17T18:59:00Z" });
  });
});
