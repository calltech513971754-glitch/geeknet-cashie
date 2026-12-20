import { describe, expect, it } from "vitest";
import { cleanName, niceModel, stamp } from "../format";
import { convTitle } from "../pages/Conversations";
import { value } from "../pages/Charts";
import type { Conversation, DayPoint } from "../bizApi";

describe("readable values", () => {
  it("shows the day when it is not today", () => {
    const now = new Date(2026, 11, 20, 9, 30);
    expect(stamp(new Date(2026, 11, 20, 9, 4).toISOString(), now)).toBe("09:04");
    expect(stamp(new Date(2026, 11, 19, 17, 30).toISOString(), now)).toBe("אתמול 17:30");
    expect(stamp(new Date(2026, 11, 18, 14, 2).toISOString(), now)).toBe("18.12 14:02");
    expect(stamp(new Date(2025, 11, 18, 14, 2).toISOString(), now)).toBe("18.12.2025 14:02");
    expect(stamp("?", now)).toBe("?");
  });
  it("drops attached file paths from a name, and keeps real names", () => {
    expect(cleanName('@"C:\\Users\\x\\.claude\\uploads\\2c4b47a8-eeeb…')).toBeNull();
    expect(cleanName('@"C:\\a b\\shot.png" תסדר את המסך')).toBe("תסדר את המסך");
    expect(cleanName("Slack integration benefits")).toBe("Slack integration benefits");
    expect(cleanName(null)).toBeNull();
  });
  it("short model names, unknown ones untouched", () => {
    expect(niceModel("claude-opus-5-5")).toBe("Opus 5.5");
    expect(niceModel("claude-haiku-5-5-20260101")).toBe("Haiku 5.5");
    expect(niceModel("claude-sonnet-5")).toBe("Sonnet 5");
    expect(niceModel("grok-4.7")).toBe("Grok 4.7");
    expect(niceModel("gpt-6-luna")).toBe("gpt-6-luna");
  });
  it("a conversation without a real name is called by its project and start", () => {
    const c = { title: '@"C:\\Users\\x\\a.png', title_source: "first_message", project_name: null, folder: "GeekNet_Cashier", provider: "anthropic", created_at: new Date(2024, 0, 5, 8, 7).toISOString() } as Conversation;
    expect(convTitle(c)).toEqual({ text: "GeekNet_Cashier · 5.1.2024 08:07", real: false });
    expect(convTitle({ ...c, title: "מסך תשלום", title_source: "manual" })).toEqual({ text: "מסך תשלום", real: true });
  });
  it("the daily chart does not count cache tokens twice (input already includes them)", () => {
    const d = { input_tokens: 100, output_tokens: 5, cache_read_tokens: 90, cache_write_tokens: 8 } as DayPoint;
    expect(value(d, "tokens", false)).toBe(105);
    expect(value({ ...d, input_tokens: null, output_tokens: null }, "tokens", false)).toBeNull();
  });
});
