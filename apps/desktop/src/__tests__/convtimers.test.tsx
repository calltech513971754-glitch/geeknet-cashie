import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { biz, type ConvTimer } from "../bizApi";
import { clock, ConversationTimers, liveSeconds } from "../components/ConversationTimers";

afterEach(() => { cleanup(); vi.restoreAllMocks(); });

const t = (over: Partial<ConvTimer>): ConvTimer => ({
  id: 1, provider: "anthropic", session_id: "s", tool: "Claude Code", title: "עבודה", folder: "site", started_at: new Date(Date.now() - 125000).toISOString(),
  last_activity_at: new Date().toISOString(), ended_at: null, state: "running", end_reason: null, project_id: null, project_name: null, client_id: null, client_name: null,
  work_item_id: null, time_entry_id: null, seconds: 120, ...over,
});

describe("conversation timers", () => {
  it("formats and counts on locally while running only", () => {
    expect(clock(3725)).toBe("1:02:05");
    expect(liveSeconds(t({}), Date.now())).toBeGreaterThanOrEqual(124);
    expect(liveSeconds(t({ state: "ended", seconds: 60 }), Date.now())).toBe(60);
  });

  it("shows every parallel conversation with its own timer and assigns a project", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 1 }), t({ id: 2, tool: "Codex", provider: "openai", title: null }), t({ id: 3, state: "ended", seconds: 600 })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [{ id: 7, name: "Acme", kind: "client", contact: null, notes: null, has_logo: false, archived: false }],
      projects: [{ id: 9, client_id: 7, client_name: "Acme", name: "Site", kind: "retainer", archived: false, mappings: [] }], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const assign = vi.spyOn(biz, "convTimerAction").mockResolvedValue();
    render(<ConversationTimers compact />);
    await waitFor(() => expect(screen.getAllByTestId("conv-timer")).toHaveLength(3));
    expect(screen.getByText(/2 שיחות נמדדות עכשיו/)).toBeTruthy();
    const ended = screen.getAllByTestId("conv-timer")[2];
    await waitFor(() => expect(ended.querySelectorAll("option").length).toBeGreaterThan(2));
    fireEvent.change(ended.querySelector('select[aria-label="פרויקט"]')!, { target: { value: "9" } });
    fireEvent.click(ended.querySelector("button.primary")!);
    await waitFor(() => expect(assign).toHaveBeenCalledWith("assign", 3, 9));
  });
});

describe("anonymous answer in the pop-up", () => {
  it("marks the timer anonymous and hides the pop-up when nothing else waits", async () => {
    const running = t({ id: 5 });
    const conv = vi.spyOn(biz, "convTimers")
      .mockResolvedValueOnce({ items: [running], enabled: true, popup: true, idle_min: 15 })
      .mockResolvedValue({ items: [{ ...running, end_reason: "anonymous" }], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const action = vi.spyOn(biz, "convTimerAction").mockResolvedValue();
    const hide = vi.spyOn(biz, "hideTimersWindow").mockResolvedValue();
    render(<ConversationTimers compact />);
    fireEvent.click(await screen.findByTestId("ct-anon"));
    await waitFor(() => expect(action).toHaveBeenCalledWith("anonymous", 5));
    await waitFor(() => expect(hide).toHaveBeenCalled());
    expect(conv).toHaveBeenCalledTimes(2);
    await waitFor(() => expect(screen.queryAllByTestId("conv-timer")).toHaveLength(0));
  });
});
