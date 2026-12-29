import { cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, expect, test, vi } from "vitest";
import { accountsApi, openWith, type LostAccount } from "../accounts";
import { api } from "../api";
import { ClaudeAccounts } from "../components/ClaudeAccounts";
import { LostAccounts } from "../components/LostAccounts";
import { fitAccounts } from "../components/PlanUsage";
import type { PlanAccountUsage } from "../types";

const lost = (over: Partial<LostAccount> = {}): LostAccount => ({ key: "k1", provider: "anthropic", place: "claude", account_id: null, email: "a@example.com", connected: false, lost_at: "2026-12-29T18:00:00Z", replaced_by: null, seen: false, ...over });
beforeEach(() => { vi.spyOn(api, "notifyUser").mockResolvedValue(undefined); });
afterEach(() => { cleanup(); vi.restoreAllMocks(); });

test("a disconnected account opens a window with one button that connects it again", async () => {
  const list = [lost()];
  vi.spyOn(accountsApi, "lost").mockImplementation(async () => [...list]);
  const connect = vi.spyOn(accountsApi, "connect").mockImplementation(async () => { list.length = 0; return { state: "ok", email: "a@example.com" }; });
  render(<LostAccounts />);
  fireEvent.click(await screen.findByTestId("connect-again"));
  await waitFor(() => expect(screen.queryByTestId("lost-popup")).toBeNull());
  expect(connect).toHaveBeenCalledWith("anthropic", "claude", "a@example.com");
  expect(api.notifyUser).toHaveBeenCalledTimes(1);
});

test("nothing disconnected, no window; a failed sign-in says so and stays", async () => {
  vi.spyOn(accountsApi, "lost").mockResolvedValueOnce([]).mockResolvedValue([lost({ replaced_by: "b@example.com" })]);
  const v = render(<LostAccounts />);
  await waitFor(() => expect(accountsApi.lost).toHaveBeenCalled());
  expect(screen.queryByTestId("lost-popup")).toBeNull();
  v.unmount();
  vi.spyOn(accountsApi, "connect").mockResolvedValue({ state: "not_signed_in" });
  render(<LostAccounts />);
  fireEvent.click(await screen.findByTestId("connect-again"));
  await screen.findByText(/ההתחברות לא הושלמה/);
  expect(screen.getByTestId("lost-popup").textContent).toContain("b@example.com");
});

test("a sign-in that waits in the browser does not hold the app", async () => {
  vi.spyOn(accountsApi, "lost").mockResolvedValueOnce([lost()]).mockResolvedValue([]);
  vi.spyOn(accountsApi, "connect").mockReturnValue(new Promise(() => {}));
  const seen = vi.spyOn(accountsApi, "seen").mockResolvedValue(undefined);
  render(<LostAccounts />);
  fireEvent.click(await screen.findByTestId("connect-again"));
  fireEvent.click(await screen.findByText("המשך בלי לחכות"));
  await waitFor(() => expect(screen.queryByTestId("lost-popup")).toBeNull());
  expect(seen).toHaveBeenCalledWith("k1", false);
});

test("later and stop following are two different answers", async () => {
  vi.spyOn(accountsApi, "lost").mockResolvedValue([lost()]);
  const seen = vi.spyOn(accountsApi, "seen").mockResolvedValue(undefined);
  render(<LostAccounts />);
  fireEvent.click(await screen.findByText("לא עכשיו"));
  fireEvent.click(screen.getByText("לא לעקוב אחרי החשבון הזה"));
  await waitFor(() => expect(seen.mock.calls).toEqual([["k1", false], ["k1", true]]));
});

test("every Claude account is listed with its own state, and removing one asks first", async () => {
  vi.spyOn(api, "claudeUsageState").mockResolvedValue({ state: "ok", accounts: [
    { place: "claude", folder: "/u/.claude", usual: true, added: false, email: "a@example.com", state: "ok" },
    { place: "claude:x", folder: "/d/account-1", usual: false, added: true, email: "b@example.com", state: "login_needed" },
  ] });
  const remove = vi.spyOn(accountsApi, "remove").mockResolvedValue(undefined);
  render(<ClaudeAccounts />);
  await screen.findByText("a@example.com");
  screen.getByText("b@example.com"); screen.getByText("לא מחובר");
  fireEvent.click(screen.getByLabelText("ניתוק והסרה: b@example.com"));
  expect(remove).not.toHaveBeenCalled();
  fireEvent.click(screen.getByText("ניתוק"));
  await waitFor(() => expect(remove).toHaveBeenCalledWith("/d/account-1"));
});

test("before the first check no account is called missing, and the list comes by itself", async () => {
  vi.useFakeTimers({ shouldAdvanceTime: true });
  vi.spyOn(api, "claudeUsageState").mockResolvedValueOnce({ state: "never", auto: true }).mockResolvedValue({ state: "ok", accounts: [{ place: "claude", folder: null, usual: true, added: false, email: "a@example.com", state: "ok" }] });
  render(<ClaudeAccounts />);
  await screen.findByText(/בודק אילו חשבונות/);
  expect(screen.queryByText(/לא נמצא חשבון/)).toBeNull();
  await vi.advanceTimersByTimeAsync(2100);
  await screen.findByText("a@example.com");
  expect(screen.queryByText(/בודק אילו חשבונות/)).toBeNull();
  vi.useRealTimers();
});

test("the copied command can't break out of its quotes", () => {
  expect(openWith("C:\\O'Neil\\x")).toBe("$env:CLAUDE_CONFIG_DIR='C:\\O''Neil\\x'; claude");
  expect(openWith("a\u2019b")).toBe("$env:CLAUDE_CONFIG_DIR='a\u2019\u2019b'; claude");
});

test("two connected accounts share one page when narrower columns make it possible", () => {
  const a = (id: string) => ({ provider: "anthropic", account_id: id, windows: [{}, {}], source: "x" }) as unknown as PlanAccountUsage;
  expect(fitAccounts([a("1"), a("2")], { w: 640, h: 150 })).toMatchObject({ compact: true, cols: 2, pages: [[{}, {}]] });
  expect(fitAccounts([a("1"), a("2")], { w: 416, h: 150 })).toMatchObject({ cols: 2, pages: [[{}, {}]] }); // a small window: slim cards
  expect(fitAccounts([a("1"), a("2")], { w: 380, h: 150 }).cols).toBe(1);
});
