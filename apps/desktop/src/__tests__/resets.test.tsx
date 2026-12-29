import { cleanup, fireEvent, render, screen, waitFor, within } from "@testing-library/react";
import { afterEach, describe, expect, it, vi } from "vitest";
import App from "../App";
import { biz } from "../bizApi";
import { PlanUsage } from "../components/PlanUsage";
import { ResetDialog } from "../components/ResetDialog";
import { resetPreviewOffers } from "../previewOffers";
import { CLAUDE_USAGE_URL, usableReset, resetsApi, resetWords, type ResetOutcome } from "../resets";
import type { PlanAccountUsage } from "../types";

afterEach(() => { cleanup(); localStorage.clear(); resetPreviewOffers(); vi.restoreAllMocks(); });
const acc = (p: Partial<PlanAccountUsage>): PlanAccountUsage => ({ provider: "openai", account_id: "acc-1", account_label: "a@example.com", organization_id: null, sessions: 0, last_session_name: null, source: "codex", windows: [], ...p });
const saved = { available: 2, items: [{ id: "late", expires_at: "2099-01-20T10:00:00Z" }, { id: "soon", expires_at: "2099-01-02T10:00:00Z" }] };

describe("quotas of the account signed in on this computer", () => {
  it("hides accounts that are not signed in here until asked", () => {
    render(<PlanUsage provider={null} plans={[acc({ connected: true }), acc({ account_id: "acc-2", account_label: "b@example.com", connected: false })]} />);
    expect(screen.queryByText("b@example.com")).toBeNull();
    fireEvent.click(screen.getByRole("button", { name: "חשבונות אחרים (1)" }));
    const card = screen.getByText("b@example.com").closest("[data-testid=plan-account]") as HTMLElement;
    expect(within(card).getByText("לא מחובר כאן")).toBeTruthy();
    expect(within(card).queryByText("איפוס")).toBeNull();
  });
  it("offers a reset only when the signed-in account has one, and uses the one that expires first", async () => {
    const use = vi.spyOn(resetsApi, "use").mockResolvedValue("reset");
    const changed = vi.fn();
    const { rerender } = render(<PlanUsage provider="openai" plans={[acc({ connected: true, resets: { available: 0, items: [] } })]} />);
    expect(screen.queryByTestId("use-reset")).toBeNull();
    rerender(<PlanUsage provider="openai" plans={[acc({ connected: null, resets: saved })]} />);
    expect(screen.queryByTestId("use-reset")).toBeNull();
    rerender(<PlanUsage provider="openai" plans={[acc({ connected: true, resets: saved })]} onChanged={changed} />);
    fireEvent.click(screen.getByTestId("use-reset"));
    const box = screen.getByTestId("reset-dialog");
    expect(box.textContent).toContain("a@example.com");
    expect(box.textContent).toContain("אי אפשר לבטל");
    expect(use).not.toHaveBeenCalled();
    fireEvent.click(within(box).getByText("שימוש באיפוס עכשיו"));
    await waitFor(() => expect(screen.getByTestId("reset-result").textContent).toContain("המכסה אופסה"));
    expect(use).toHaveBeenCalledTimes(1);
    expect(use).toHaveBeenCalledWith("acc-1", "soon");
    expect(within(box).queryByText("שימוש באיפוס עכשיו")).toBeNull();
    fireEvent.click(within(box).getByText("סגירה"));
    expect(changed).toHaveBeenCalled();
  });
  it("sends the owner to Anthropic's page for Claude, only on a click", async () => {
    const open = vi.spyOn(biz, "openSafeUrl").mockResolvedValue(undefined);
    render(<PlanUsage provider="anthropic" plans={[acc({ provider: "anthropic", connected: true })]} />);
    fireEvent.click(screen.getByText("איפוס"));
    expect(open).not.toHaveBeenCalled();
    fireEvent.click(screen.getByText("פתיחת דף השימוש של Claude"));
    expect(open).toHaveBeenCalledWith(CLAUDE_USAGE_URL);
  });
  it("shows this month's real cost and the estimate apart, and unknown is not zero", () => {
    render(<PlanUsage provider="openai" plans={[acc({ connected: true, tokens_month: 800000, requests_month: 90, month: { requests: 90, tokens: 800000, requests_without_tokens: 0, api_usd: null, estimate_usd: "12.25", requests_without_cost: 4 } })]} />);
    fireEvent.click(screen.getByText(/החודש: 800/));
    const facts = screen.getByTestId("month-facts").textContent!;
    expect(facts).toContain("עלות API אמיתיתאין");
    expect(facts).toContain("≈$12.25");
    expect(facts).toContain("היצרן לא מוסר את זה כאן");
  });
});

describe("the reset dialog", () => {
  const target = { accountId: "acc-1", creditId: "soon", who: "a@example.com", expiresAt: null };
  it("says plainly what came out, and lets him press again only when the answer is unclear", async () => {
    for (const out of ["nothing_to_reset", "no_credit", "other_account", "unknown"] as ResetOutcome[]) {
      vi.spyOn(resetsApi, "use").mockResolvedValue(out);
      render(<ResetDialog target={target} onClose={() => {}} />);
      fireEvent.click(screen.getByText(resetWords.he.go));
      expect((await screen.findByTestId("reset-result")).textContent).toBe(resetWords.he[out]);
      expect(Boolean(screen.queryByText(resetWords.he.go))).toBe(out === "unknown");
      cleanup();
    }
  });
  it("shows an error and does nothing on Esc but close", async () => {
    vi.spyOn(resetsApi, "use").mockRejectedValue(new Error("Codex לא נמצא"));
    const close = vi.fn();
    render(<ResetDialog target={target} onClose={close} />);
    fireEvent.click(screen.getByText(resetWords.he.go));
    expect((await screen.findByRole("alert")).textContent).toContain("Codex לא נמצא");
    fireEvent.keyDown(window, { key: "Escape" });
    expect(close).toHaveBeenCalledWith(null);
  });
  it("has every word in the three languages, and picks the reset that expires first", () => {
    for (const l of ["en", "ar"] as const) expect(Object.entries(resetWords[l]).filter(([, v]) => !v.trim() || /[\u0590-\u05FF]/.test(v))).toEqual([]);
    const now = Date.parse("2026-12-29T00:00:00Z");
    expect(usableReset(saved, now)?.id).toBe("soon");
    expect(usableReset(saved, Date.parse("2099-01-03T00:00:00Z"))?.id).toBe("late");
    expect(usableReset(saved, Date.parse("2099-02-03T00:00:00Z"))).toBeUndefined();
    expect(usableReset({ available: 0, items: saved.items }, now)).toBeUndefined();
    expect(usableReset({ available: 1, items: [] }, now)).toBeNull();
  });
  it("can be opened from the pop-up of an offer that is saved in the account", async () => {
    localStorage.setItem("preview_offers", "new"); localStorage.setItem("lang", "he"); resetPreviewOffers();
    render(<App />);
    const box = await screen.findByTestId("offer-popup");
    fireEvent.click(within(box).getByLabelText("הבא")); fireEvent.click(within(box).getByLabelText("הבא"));
    expect(within(box).getByTestId("offer-fit").textContent).toContain("demo-c@example.com");
    fireEvent.click(within(box).getByTestId("offer-reset"));
    expect(screen.getByTestId("reset-dialog")).toBeTruthy();
    fireEvent.keyDown(window, { key: "Escape" });
    await waitFor(() => expect(screen.queryByTestId("reset-dialog")).toBeNull());
    expect(screen.getByTestId("offer-popup")).toBeTruthy();
  });
});
