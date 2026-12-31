// The extension on claude.ai's "Settings > Usage" window, with the wording of the real page (seen 2026-12-31; the $1,500 is made up, to test the comma): only Duet's meter and
// the plan's week leave the page.
import { expect, it, vi } from "vitest";

const sent: Record<string, unknown>[] = [];
const PAGE = `<nav><button><span>JOSEPH</span></button><p>private chat name</p></nav>
<div role="dialog"><h2>Usage</h2>
<section><h3>On track. You should reach Saturday’s reset with room to spare.</h3>
 <div><div><button>This week<svg></svg></button><button>2x usage until Jan 3</button><p>Resets Saturday 12:00 PM</p></div><div role="meter"></div><span>Now: day 6 of 7</span><span>36%</span></div></section>
<section><h3>Usage we’re covering for you</h3><div><button><span>Holiday usage</span></button><p>Ends Jan 3</p><span>2x as far</span></div>
 <div role="group" aria-label="Claude Duet credit"><div><div><button>Claude Duet credit<svg></svg></button><p>Resets Sat 12:00 PM</p></div><div role="meter"></div><span>$302.92 / $1,500 USD used</span></div>
 <p>It comes from promotional credits, so it doesn’t count toward your plan’s limits.</p>
 <div><p>24-hour limit</p><p>Resets Fri 12:20 PM</p><div role="meter"></div><span>$4.55 / $75 USD used</span></div></div></section>
<section><h3>Usage credits</h3><p>$0.00 of $92.28 this month</p></section></div>`;

it("reads Duet's meter and the week, and nothing else", async () => {
  vi.useFakeTimers({ now: new Date(2026, 11, 31, 13, 30), shouldAdvanceTime: true });
  Object.defineProperty(window, "location", { value: new URL("https://claude.ai/new#settings/usage"), writable: true });
  document.title = "Claude";
  document.body.innerHTML = PAGE;
  (globalThis as unknown as { chrome: unknown }).chrome = {
    runtime: { getURL: () => "./sites.js", sendMessage: (m: Record<string, unknown>, cb?: (a: unknown) => void) => { sent.push(m); cb?.({ ok: true }); }, onMessage: { addListener: () => {} } },
    storage: { local: { get: async () => ({}) } },
  };
  await import("../../../../extension/src/content.js");
  const got = () => sent.filter((m) => m.type === "claude_usage");
  await vi.waitFor(() => expect(got()).toHaveLength(1), { timeout: 8000 }); // the script loads its site list first
  const sat = new Date(2027, 0, 2, 12, 0).toISOString();
  expect(got()).toEqual([{ type: "claude_usage", host: "claude.ai", usage: {
    week_percentage: 36, week_resets_at: sat,
    duet: { used_usd: 302.92, limit_usd: 1500, resets_at: sat },
    duet_day: { used_usd: 4.55, limit_usd: 75, resets_at: new Date(2027, 0, 1, 12, 20).toISOString() },
  } }]);
  expect(JSON.stringify(sent)).not.toMatch(/JOSEPH|private|92\.28/);
  // the page stays open past the reset: the same words are not a new reading
  vi.setSystemTime(new Date(2027, 0, 2, 12, 5));
  document.querySelector("nav")!.append(document.createElement("i"));
  await new Promise((r) => { setTimeout(r, 2500); vi.advanceTimersByTime(2500); });
  expect(got()).toHaveLength(1);
  // the credit is gone from the page: nothing is sent, nothing is made up
  document.querySelector("[role=group]")!.remove();
  await new Promise((r) => { setTimeout(r, 2500); vi.advanceTimersByTime(2500); });
  expect(got()).toHaveLength(1);
  vi.useRealTimers();
}, 15_000);
