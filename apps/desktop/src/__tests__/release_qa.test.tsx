// QA of the release (Chloe, 2026-12-29): every screen in every language with broken data, and the steps that cannot be
// taken back or that touch private pictures. `it.fails` = a known fault with its proof: it turns red when the fault is
// fixed, and then `.fails` is deleted.
import { act, cleanup, fireEvent, render, screen, waitFor } from "@testing-library/react";
import { afterEach, beforeEach, describe, expect, it, vi } from "vitest";
const host = vi.hoisted(() => ({ answers: {} as Record<string, (a: Record<string, unknown>) => unknown>, calls: [] as { cmd: string; args: Record<string, unknown> }[] }));
vi.mock("../preview", async (orig) => {
  const m = await orig<typeof import("../preview")>();
  return { ...m, previewInvoke: async (cmd: string, args: Record<string, unknown> = {}) => { host.calls.push({ cmd, args }); return host.answers[cmd] ? host.answers[cmd](args) : m.previewInvoke(cmd, args); } };
});
import App from "../App";
import { reloadBars } from "../bars";
import { BizDialog } from "../components/BizDialog";
import { BugReportDialog } from "../components/BugReport";
import { ConvSumDialog } from "../components/ConvSum";
import { OfferPopup } from "../components/OfferPopup";
import type { Offer, OffersHook } from "../offers";
import { footPages, railPages } from "../screens";
import type { PlanAccountUsage } from "../types";

beforeEach(() => { localStorage.clear(); reloadBars(); host.answers = {}; host.calls = []; });
afterEach(() => { cleanup(); vi.restoreAllMocks(); vi.unstubAllGlobals(); });
const settle = () => act(async () => { for (let i = 0; i < 6; i++) await new Promise((r) => setTimeout(r, 0)); });
const sent = (cmd: string) => host.calls.filter((c) => c.cmd === cmd).map((c) => c.args);

/** Every word the person or a screen reader gets. */
function wordsOf(root: ParentNode): string[] {
  const out: string[] = [];
  root.querySelectorAll("*").forEach((e) => {
    for (const a of ["aria-label", "title", "placeholder", "alt"]) if (e.hasAttribute(a)) out.push(e.getAttribute(a)!);
    e.childNodes.forEach((n) => { if (n.nodeType === Node.TEXT_NODE && n.textContent!.trim()) out.push(n.textContent!.trim()); });
  });
  return out;
}
const hole = /undefined|NaN|\{\d\}|\{n\}|Invalid Date|\[object|\bnull\b/;
const LONG = "שם ארוך מאוד של חשבון ".repeat(9) + "VeryLongEnglishNameWithoutSpaces".repeat(6);
/** Twelve cards with everything that can be missing, too long or of a kind the app does not know. */
const oddPlans = Array.from({ length: 12 }, (_, i): PlanAccountUsage => ({
  provider: ["anthropic", "openai", "google", "xai", "somebody"][i % 5], account_id: i % 3 ? `acc-${i}` : null, account_label: i % 2 ? LONG + i : null, organization_id: null, sessions: 0, last_session_name: i % 2 ? LONG : null, source: "x",
  connected: [true, null][i % 2], plan: [null, "mystery_plan", ""][i % 3], resets: i % 2 ? { available: 5, items: [{ id: "a", expires_at: null }] } : null, tokens_month: null, requests_month: null,
  month: i % 2 ? { requests: 0, tokens: null, requests_without_tokens: 0, api_usd: null, estimate_usd: null, requests_without_cost: 9 } : null,
  windows: i % 4 ? [{ window: "odd:weird-id", used_percentage: null, remaining_percentage: null, resets_at: null, reset_since_report: false, used_usd: null, limit_usd: null, observed_at: "not a date", tokens_in_window: null, requests_in_window: null, requests_without_tokens: null }] : [],
}));

async function walk() {
  const bad = new Set<string>();
  render(<App />);
  await settle();
  for (const p of [...railPages, ...footPages]) {
    fireEvent.click(document.querySelector<HTMLElement>(`.rail [data-page="${p}"]`)!);
    await settle();
    const main = document.querySelector("main");
    if (!main) return [`${p}: nothing on screen`];
    wordsOf(document.body).filter((x) => hole.test(x)).forEach((x) => bad.add(`${p}: ${x.slice(0, 120)}`));
    main.querySelectorAll<HTMLInputElement>("button,input:not([hidden]),select,textarea").forEach((e) => {
      if (!(e.getAttribute("aria-label") || e.title || e.textContent?.trim() || e.labels?.[0]?.textContent?.trim())) bad.add(`${p}: no name for ${e.outerHTML.slice(0, 120)}`);
    });
  }
  return [...bad];
}

describe("every screen", () => {
  it.each(["he", "ar", "en"])("%s: no empty places in the texts, and every control has a name", async (lang) => {
    localStorage.setItem("lang", lang);
    expect(await walk()).toEqual([]);
  }, 30_000);
  it("still stands with twelve odd accounts: long names, unknown plans, no windows, no dates", async () => {
    host.answers.plan_usage = () => oddPlans;
    expect(await walk()).toEqual([]);
  }, 30_000);
});

describe("a fault report", () => {
  const file = () => new File([new Uint8Array([0x89, 0x50, 0x4e, 0x47])], "screen.png", { type: "image/png" });
  it("sends the picture with the covers painted into it, never the original", async () => {
    const drawn: string[] = [];
    vi.stubGlobal("Image", class { src = ""; naturalWidth = 4000; naturalHeight = 1000; decode() { return Promise.resolve(); } });
    vi.spyOn(HTMLCanvasElement.prototype, "getContext").mockReturnValue({
      fillStyle: "", drawImage: () => { drawn.push("picture"); }, fillRect(this: { fillStyle: string }, x: number, y: number, w: number, h: number) { drawn.push(`${this.fillStyle} ${x},${y},${w},${h}`); },
    } as never);
    vi.spyOn(HTMLCanvasElement.prototype, "toDataURL").mockReturnValue("data:image/jpeg;base64,COVERED");
    render(<BugReportDialog onClose={() => {}} />);
    fireEvent.change(screen.getByLabelText("מה קרה?"), { target: { value: "x" } });
    fireEvent.change(screen.getByTestId("bug-file"), { target: { files: [file()] } });
    fireEvent.click(await screen.findByText("הוספת כיסוי"));
    fireEvent.click(screen.getByText("שליחת הדיווח"));
    await screen.findByTestId("bug-sent");
    // 4000 px wide becomes 1920; the cover is drawn last, in black, over its whole place
    expect(drawn).toEqual(["#fff 0,0,1920,480", "picture", "#000 672,201,577,78"]);
    expect(sent("send_bug_report")[0].image).toBe("data:image/jpeg;base64,COVERED");
  });
  it("after a failure keeps the text and sends again under the same reference; without details no error goes out", async () => {
    let fail = true;
    host.answers.send_bug_report = () => { if (fail) throw new Error("אין חיבור"); return { id: "GC-20261229-AAAAAA", at: "", what: "", has_image: false }; };
    render(<BugReportDialog onClose={() => {}} />);
    fireEvent.change(screen.getByLabelText("מה קרה?"), { target: { value: "הכפתור לא עובד" } });
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText("שליחת הדיווח"));
    expect((await screen.findByRole("alert")).textContent).toContain("אין חיבור");
    fail = false;
    fireEvent.click(screen.getByText("שליחת הדיווח"));
    await screen.findByTestId("bug-sent");
    const [a, b] = sent("send_bug_report");
    expect(b).toEqual(a);
    expect(b).toMatchObject({ what: "הכפתור לא עובד", includeDetails: false, errors: [], contact: null, image: null });
    expect(String(b.reference)).toMatch(/^[0-9a-f-]{36}$/);
  });
  it.fails("KNOWN: 'what is sent' shows the technical details as attached also when they are switched off", async () => {
    render(<BugReportDialog onClose={() => {}} />);
    fireEvent.click(screen.getByRole("checkbox"));
    fireEvent.click(screen.getByText("מה נשלח?"));
    expect((await screen.findByRole("dialog", { name: "מה נשלח" })).textContent).not.toContain("סכמת נתונים");
  });
});

describe("the sum of several conversations", () => {
  const sum = (n: number) => { const s = { requests: n, tokens: n, requests_without_tokens: 0, api_usd: null, estimate_usd: String(n), requests_without_cost: 0 }; return { rows: [{ id: "a", title: "A", provider: null, sum: s }], total: s }; };
  it.fails("KNOWN: the numbers of one calculation stay on screen under the name of another when it fails to load", async () => {
    host.answers.saved_sums = () => [{ id: "s", name: "other site", conversations: ["b"] }];
    host.answers.conversation_sum = (a) => { if ((a.ids as string[])[0] === "a") return sum(777); throw new Error("busy"); };
    render(<ConvSumDialog ids={["a"]} onIds={() => {}} onClose={() => {}} />);
    await screen.findAllByText("777");
    fireEvent.click(screen.getByRole("button", { name: /other site/ }));
    await screen.findByRole("alert");
    expect(screen.queryAllByText("777")).toHaveLength(0);
  });
  it.fails("KNOWN: two quick clicks on save make two saved calculations", async () => {
    host.answers.conversation_sum = () => sum(1);
    host.answers.save_sum = () => new Promise(() => {});
    render(<ConvSumDialog ids={["a"]} onIds={() => {}} onClose={() => {}} />);
    fireEvent.change(await screen.findByLabelText(/שם לחישוב/), { target: { value: "x" } });
    fireEvent.click(screen.getByText("שמירת החישוב"));
    fireEvent.click(screen.getByText("שמירת החישוב"));
    expect(sent("save_sum")).toHaveLength(1);
  });
});

describe("a saved Codex reset from the pop-up", () => {
  const t = (s: string) => ({ he: s, en: s, ar: s });
  const offer: Offer = { id: "codex-saved-1", maker: "Codex", provider: "openai", kind: "reset", published_at: "2026-12-29T00:00:00Z", ends_at: null, ends_exact: true, confirmed: true, url: "https://help.openai.com/x", host: "help.openai.com", title: t("t"), what: t("w"), who: t("w"), todo: t("d"), fit: "yes", fit_accounts: ["me@example.com"], saved_reset: { account_id: "acc", credit_id: "c1" }, ended: false, answer: null, pending: true };
  const hook = (offers: Offer[]): OffersHook => ({ state: { offers, updated_at: "", last_check: null, last_error: null, popup_on: true }, load: async () => {}, answer: async () => {} });
  it("one click on the last button uses one reset, also when it is pressed twice", async () => {
    host.answers.codex_use_reset = () => new Promise(() => {});
    render(<OfferPopup offers={hook([offer])} />);
    fireEvent.click(screen.getByTestId("offer-reset"));
    expect(sent("codex_use_reset")).toEqual([]);
    const go = screen.getByText("שימוש באיפוס עכשיו");
    fireEvent.click(go); fireEvent.click(go);
    expect(sent("codex_use_reset")).toEqual([{ accountId: "acc", creditId: "c1" }]);
    fireEvent.keyDown(window, { key: "Escape" });
    expect(screen.getByTestId("reset-dialog")).toBeTruthy(); // stays while the answer is on its way
  });
  it.fails("KNOWN: the result of the reset disappears, because the used offer leaves the list before it can be read", async () => {
    const { rerender } = render(<OfferPopup offers={hook([offer])} />);
    // the app tells the page "offers changed" before it answers the click
    host.answers.codex_use_reset = async () => { rerender(<OfferPopup offers={hook([])} />); return "reset"; };
    fireEvent.click(screen.getByTestId("offer-reset"));
    fireEvent.click(screen.getByText("שימוש באיפוס עכשיו"));
    await settle();
    expect(screen.queryByTestId("reset-result")).toBeTruthy();
  });
});

describe("windows of the business screens", () => {
  it.fails("KNOWN: BizDialog does not take the focus, does not keep Tab inside and does not give the focus back", async () => {
    render(<BizDialog title="q" onClose={() => {}}><button>one</button><button>two</button></BizDialog>);
    const box = screen.getByRole("dialog");
    await waitFor(() => expect(box.contains(document.activeElement)).toBe(true), { timeout: 200 });
    screen.getByText("two").focus();
    fireEvent.keyDown(document.activeElement!, { key: "Tab" });
    expect(document.activeElement).toBe(screen.getByText("one"));
  });
});
