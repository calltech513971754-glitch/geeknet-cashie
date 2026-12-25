import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import { api } from "../api";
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

  it("shows every parallel conversation with its own timer and assigns as soon as a project is chosen", async () => {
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
    // choosing the project is the assignment: there is no separate "assign" button any more
    expect(ended.querySelector("button.primary")).toBeNull();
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

describe("new client and project from the pop-up", () => {
  it("creates a client, then a project under it, and assigns the timer to it", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 4 })], enabled: true, popup: true, idle_min: 15 });
    const base = { progress: {}, contracts: [], balances: {}, unmapped_folders: [] };
    const acme = { id: 7, name: "Acme", kind: "client" as const, contact: null, notes: null, has_logo: false, archived: false };
    const site = { id: 9, client_id: 7, client_name: "Acme", name: "Site", kind: "retainer" as const, archived: false, mappings: [] };
    vi.spyOn(biz, "overview")
      .mockResolvedValueOnce({ clients: [], projects: [], ...base })
      .mockResolvedValueOnce({ clients: [acme], projects: [], ...base })
      .mockResolvedValue({ clients: [acme], projects: [site], ...base });
    const addClient = vi.spyOn(biz, "addClient").mockResolvedValue(7);
    const addProject = vi.spyOn(biz, "addProject").mockResolvedValue(9);
    const action = vi.spyOn(biz, "convTimerAction").mockResolvedValue();
    render(<ConversationTimers compact />);
    const row = (await screen.findAllByTestId("conv-timer"))[0];
    fireEvent.change(row.querySelector('select[aria-label="לקוח"]')!, { target: { value: "__new" } });
    fireEvent.change(screen.getByLabelText("שם לקוח חדש"), { target: { value: "Acme" } });
    fireEvent.click(screen.getByTestId("ct-new-client").querySelector("button")!);
    await waitFor(() => expect(addClient).toHaveBeenCalledWith("Acme", "client"));
    fireEvent.change(await screen.findByLabelText("שם פרויקט חדש"), { target: { value: "Site" } });
    fireEvent.click(screen.getByTestId("ct-new-project").querySelector("button")!);
    await waitFor(() => expect(addProject).toHaveBeenCalledWith(7, "Site", "retainer"));
    await waitFor(() => expect((row.querySelector('select[aria-label="פרויקט"]') as HTMLSelectElement).value).toBe("9"));
    await waitFor(() => expect(action).toHaveBeenCalledWith("assign", 4, 9));
  });
});

describe("two measuring channels", () => {
  it("switches a conversation to measured-without-billing and keeps it open", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 8 })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const action = vi.spyOn(biz, "convTimerAction").mockResolvedValue();
    render(<ConversationTimers compact />);
    expect((await screen.findByTestId("ct-billable")).getAttribute("aria-checked")).toBe("true");
    fireEvent.click(screen.getByTestId("ct-billable"));
    expect(action).not.toHaveBeenCalled();
    fireEvent.click(screen.getByTestId("ct-unbilled"));
    await waitFor(() => expect(action).toHaveBeenCalledWith("not_billable", 8));
  });
});

describe("fixing the conversation name from the pop-up", () => {
  it("renames the conversation by its session, from the pencil in the timer row", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 8, title: "New chat" })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const rename = vi.spyOn(api, "renameSession").mockResolvedValue();
    render(<ConversationTimers compact />);
    fireEvent.click(await screen.findByTestId("ct-rename"));
    const box = screen.getByLabelText("שם השיחה");
    fireEvent.change(box, { target: { value: "אתר Acme: דף הבית" } });
    fireEvent.keyDown(box, { key: "Enter" });
    await waitFor(() => expect(rename).toHaveBeenCalledWith(expect.anything(), expect.any(String), "אתר Acme: דף הבית"));
  });
});

describe("jump back to the conversation", () => {
  it("shows a jump button only when the app knows a link, and opens it by timer id", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 6, open_link: "codex://threads/019b2c3d-aaaa" }), t({ id: 7 })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const open = vi.spyOn(biz, "openConvTimerLink").mockResolvedValue();
    render(<ConversationTimers compact />);
    await waitFor(() => expect(screen.getAllByTestId("conv-timer")).toHaveLength(2));
    expect(screen.getAllByTestId("ct-open")).toHaveLength(1);
    fireEvent.click(screen.getByTestId("ct-open"));
    await waitFor(() => expect(open).toHaveBeenCalledWith(6));
  });

  it("the + next to the project list asks for a client first when none is chosen", async () => {
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 8 })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    render(<ConversationTimers compact />);
    fireEvent.click(await screen.findByTestId("ct-add-project"));
    expect(screen.getByTestId("ct-new-client")).toBeTruthy();
  });
});

describe("Fable alarm and model switch in the pop-up", () => {
  it("chimes softly once per new Fable conversation, pulses, and the Settings switch turns it off", async () => {
    const { FableAlarm } = await import("../components/FableAlarm");
    const lg = await import("../components/LoopGuard");
    const siren = vi.spyOn(lg, "playSoftChime").mockReturnValue(() => {});
    localStorage.clear();
    const s = { session_id: "fab1", title: "בניית אתר", account: null, channel: "cli", provider: "anthropic", last: new Date().toISOString(), tokens: 10, row: {} as never };
    const { rerender } = render(<FableAlarm list={[s]} />);
    expect((await screen.findByTestId("fable-alarm")).className).toContain("flash");
    expect(screen.getByText("תזכורת: שיחת Fable פעילה")).toBeTruthy();
    rerender(<FableAlarm list={[{ ...s }]} />);
    expect(siren).toHaveBeenCalledTimes(1);
    cleanup();
    render(<FableAlarm list={[s]} />); // reopened pop-up: no second siren, no flash
    expect(siren).toHaveBeenCalledTimes(1);
    expect(screen.getByTestId("fable-alarm").className).not.toContain("flash");
    // the background loop's repeat reminder: chime again, pulse again, a dismissed banner comes back
    fireEvent.click(screen.getByLabelText("הבנתי"));
    expect(screen.queryByTestId("fable-alarm")).toBeNull();
    await act(async () => { await Promise.resolve(); window.dispatchEvent(new Event("fable-remind")); });
    expect(siren).toHaveBeenCalledTimes(2);
    expect(screen.getByTestId("fable-alarm").className).toContain("flash");
    cleanup();
    localStorage.setItem("fable_siren", "off");
    render(<FableAlarm list={[{ ...s, session_id: "fab2" }]} />);
    expect(screen.queryByTestId("fable-alarm")).toBeNull();
    expect(siren).toHaveBeenCalledTimes(2);
    localStorage.clear();
  });

  it("offers a model switch only on a running Claude Code row and hands off to the chosen model", async () => {
    const { canSwitchModel } = await import("../components/ConversationTimers");
    expect(canSwitchModel(t({}))).toBe(true);
    expect(canSwitchModel(t({ provider: "openai", tool: "Codex" }))).toBe(false);
    expect(canSwitchModel(t({ state: "ended" }))).toBe(false);
    const { api } = await import("../api");
    vi.spyOn(biz, "convTimers").mockResolvedValue({ items: [t({ id: 8, session_id: "abc" })], enabled: true, popup: true, idle_min: 15 });
    vi.spyOn(biz, "overview").mockResolvedValue({ clients: [], projects: [], progress: {}, contracts: [], balances: {}, unmapped_folders: [] });
    const ho = vi.spyOn(api, "sessionHandoff").mockResolvedValue({ path: "x", prompt: "p", cwd: "c", title: null, requests: 1, files: 0, target: "opus", launched: true, launch_error: null } as never);
    render(<ConversationTimers compact fableIds={["abc"]} />);
    const row = await screen.findByTestId("conv-timer");
    expect(row.className).toContain("ct-fable");
    fireEvent.change(row.querySelector('select[aria-label="החלף מודל"]')!, { target: { value: "opus" } });
    fireEvent.click(screen.getByText("החלף מודל"));
    await waitFor(() => expect(ho).toHaveBeenCalledWith("abc", true, "opus"));
    expect(await screen.findByText(/Claude Code על Opus/)).toBeTruthy();
  });
});
