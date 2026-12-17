// The browser extension's content script, run in jsdom on a fake grok.com page: a sent message is
// reported once (Enter + button click of the same send) with the tab's conversation id and title,
// nothing is read from the message text.
import { afterEach, describe, expect, it, vi } from "vitest";

const sent: Record<string, unknown>[] = [];

describe("browser extension content script", () => {
  afterEach(() => { vi.useRealTimers(); });
  it("counts each sent message once and never sends the text", async () => {
    Object.defineProperty(window, "location", { value: new URL("https://grok.com/c/0b6f1c1e-7f5e-4c1e"), writable: true });
    document.title = "הצעת מחיר ללקוח - Grok";
    document.body.innerHTML = `<button aria-label="Model select">Grok 4</button><textarea id="box"></textarea><button type="submit" aria-label="Submit">↑</button>`;
    (globalThis as unknown as { chrome: unknown }).chrome = {
      runtime: {
        getURL: () => "./sites.js",
        sendMessage: (m: Record<string, unknown>) => { sent.push(m); },
        onMessage: { addListener: () => {} },
      },
      storage: { local: { get: async () => ({}) } },
    };
    await import("../../../../extension/src/content.js");
    await new Promise((r) => setTimeout(r, 50));
    const box = document.getElementById("box") as HTMLTextAreaElement;
    box.value = "secret question";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    (document.querySelector("button[type=submit]") as HTMLButtonElement).click(); // same send
    const msgs = () => sent.filter((m) => m.type === "message_sent");
    await new Promise((r) => setTimeout(r, 4100)); // reported a moment later (a new chat gets its address)
    expect(msgs()).toHaveLength(1);
    expect(msgs()[0]).toMatchObject({ host: "grok.com", provider: "xai", model_displayed: "Grok 4", conversation_id: "0b6f1c1e-7f5e-4c1e", title: "הצעת מחיר ללקוח" });
    expect(sent.filter((m) => m.type === "conversation")).toHaveLength(1);
    expect(JSON.stringify(sent)).not.toContain("secret");
    // Shift+Enter is a new line, an empty box is not a send
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true }));
    expect(msgs()).toHaveLength(1);
    await new Promise((r) => setTimeout(r, 1600));
    box.value = "";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(msgs()).toHaveLength(1);
    (document.querySelector("button[type=submit]") as HTMLButtonElement).click();
    await new Promise((r) => setTimeout(r, 4100));
    expect(msgs()).toHaveLength(2);
  }, 20_000);
});
