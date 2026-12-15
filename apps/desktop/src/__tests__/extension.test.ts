// The browser extension's content script, run in jsdom on a fake grok.com page: a sent message is
// reported once (Enter + button click of the same send), nothing is read from the message text.
import { afterEach, describe, expect, it, vi } from "vitest";

const sent: Record<string, unknown>[] = [];

describe("browser extension content script", () => {
  afterEach(() => { vi.useRealTimers(); });
  it("counts each sent message once and never sends the text", async () => {
    Object.defineProperty(window, "location", { value: new URL("https://grok.com/chat/1"), writable: true });
    document.body.innerHTML = `<button aria-label="Model select">Grok 4</button><div id="composer"><textarea id="box"></textarea><button type="submit" aria-label="Submit">↑</button></div><div id="cookies"><button type="submit" id="accept">Accept all</button><button aria-label="Send feedback">x</button></div>`;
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
    (document.querySelector("#composer button") as HTMLButtonElement).click(); // same send
    const msgs = () => sent.filter((m) => m.type === "message_sent");
    expect(msgs()).toHaveLength(1);
    expect(msgs()[0]).toMatchObject({ host: "grok.com", provider: "xai", model_displayed: "Grok 4" });
    expect(JSON.stringify(sent)).not.toContain("secret");
    // Shift+Enter is a new line, an empty box is not a send
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", shiftKey: true, bubbles: true }));
    expect(msgs()).toHaveLength(1);
    await new Promise((r) => setTimeout(r, 1600));
    box.value = "";
    box.dispatchEvent(new KeyboardEvent("keydown", { key: "Enter", bubbles: true }));
    expect(msgs()).toHaveLength(1);
    // a send button with an empty message box, a cookie banner's submit button and a "Send feedback"
    // button far from the message box are not messages (cookie buttons were counted before 0.2.2)
    (document.querySelector("#composer button") as HTMLButtonElement).click();
    (document.getElementById("accept") as HTMLButtonElement).click();
    box.value = "next";
    (document.querySelector("#cookies button[aria-label]") as HTMLButtonElement).click();
    expect(msgs()).toHaveLength(1);
    await new Promise((r) => setTimeout(r, 1600));
    (document.querySelector("#composer button") as HTMLButtonElement).click();
    expect(msgs()).toHaveLength(2);
  }, 10_000);
});
