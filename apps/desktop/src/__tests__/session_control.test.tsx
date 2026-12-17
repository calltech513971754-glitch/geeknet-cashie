import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it } from "vitest";
import { SessionControl, controllable } from "../components/SessionControl";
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

  it("pause, resume and hand off change the conversation's state", async () => {
    render(<SessionControl r={row({ session_id: "sess-pause-1" })} />);
    fireEvent.click(await screen.findByText("השהה"));
    expect(await screen.findByText("מושהית")).toBeTruthy();
    fireEvent.click(await screen.findByText("המשך שיחה"));
    await waitFor(() => expect(screen.queryByText("מושהית")).toBeNull());
    fireEvent.click(screen.getByText("העבר לסשן חדש"));
    expect(await screen.findByText("הועברה לסשן חדש")).toBeTruthy();
    expect(screen.getByText(/סיכום ההעברה נשמר/)).toBeTruthy();
  });
});
