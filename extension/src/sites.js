// Allowlist and updatable selectors. Selectors are best-effort and UNVERIFIED against live
// sites in this build: when none matches, the extension reports a collection failure
// instead of guessing. Users/maintainers can override via chrome.storage.local "selectorOverrides".
// `send`: the site's own send button (used only to notice that a message was sent; its text is never read).
export const SEND_FALLBACK = ["button[aria-label*='Send' i]", "button[aria-label*='Submit' i]", "button[aria-label*='שלח']", "button[data-testid*='send' i]", "button[type='submit']"];
export const SITES = {
  "chatgpt.com": { provider: "openai", model: ["[data-testid='model-switcher-dropdown-button']", "button[aria-label*='Model']"], stop: ["[data-testid='stop-button']", "button[aria-label*='Stop']"], send: ["[data-testid='send-button']", "#composer-submit-button"] },
  "claude.ai": { provider: "anthropic", model: ["[data-testid='model-selector-dropdown']", "button[data-testid*='model']"], stop: ["button[aria-label*='Stop']"], send: ["button[aria-label*='Send message' i]"] },
  "gemini.google.com": { provider: "google", model: ["[data-test-id='bard-mode-menu-button']", "button[aria-label*='mode']"], stop: ["button[aria-label*='Stop']"], send: ["button.send-button", "button[aria-label*='Send message' i]"] },
  "grok.com": { provider: "xai", model: ["button[aria-label*='Model']", "[id*='model-select']"], stop: ["button[aria-label*='Stop']"], send: ["button[aria-label*='Submit' i]", "button[type='submit']"] },
};
