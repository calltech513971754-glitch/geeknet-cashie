// Allowlist and updatable selectors. Selectors are best-effort and UNVERIFIED against live
// sites in this build: when none matches, the extension reports a collection failure
// instead of guessing. Users/maintainers can override via chrome.storage.local "selectorOverrides".
export const SITES = {
  "chatgpt.com": { provider: "openai", model: ["[data-testid='model-switcher-dropdown-button']", "button[aria-label*='Model']"], stop: ["[data-testid='stop-button']", "button[aria-label*='Stop']"] },
  "claude.ai": { provider: "anthropic", model: ["[data-testid='model-selector-dropdown']", "button[data-testid*='model']"], stop: ["button[aria-label*='Stop']"] },
  "gemini.google.com": { provider: "google", model: ["[data-test-id='bard-mode-menu-button']", "button[aria-label*='mode']"], stop: ["button[aria-label*='Stop']"] },
  "grok.com": { provider: "xai", model: ["button[aria-label*='Model']", "[id*='model-select']"], stop: ["button[aria-label*='Stop']"] },
};
