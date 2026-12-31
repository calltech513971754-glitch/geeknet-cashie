# Security

Trust boundaries: UI (webview) ↔ Tauri host (typed commands only, `core:default` capability); host ↔ OS credential store;
collector (loopback) ↔ local exporters; native host ↔ Chrome extension.

- **Secrets**: API keys and the collector token are stored only via `keyring` (Windows Credential Manager, macOS Keychain,
  Secret Service). Never in SQLite, logs, exports, backups or the extension. If the store is unavailable the collector token is
  ephemeral and the UI says so; Claude Code settings are then not written (no silent plaintext fallback).
- **Collector**: binds `127.0.0.1` only; every route requires `Authorization: Bearer` (constant-time compare); any request with an
  `Origin` header is refused (blocks web pages); auth before body parsing; 4 MiB cap; bounded queue. No CORS.
- **Extension**: allowlisted hosts only; reads only the visible model label, and on the owner's own usage pages (grok.com, claude.ai) the quota numbers and reset times; no cookies/session tokens; native host re-validates host↔provider.
- **Redaction**: `geeknet_core::redact` strips provider key shapes, Authorization/api-key headers, secret query params and cookies from
  audit details, stored observation payloads, account check details and CSV cells. URLs are reduced to scheme://host/path.
- **Stop**: only owned process trees; never by name; no WSL/Docker global stop. Separate permission for monitoring vs stopping is planned.
- **Pairing of other PCs**: not implemented; no listening port beyond loopback.
- Content of prompts/responses: never collected (Claude Code content gates stay off; extension reads no content).
- Conversation names (v0.1.4, owner's request): the title Claude Code gives a session (`session_name`) is stored locally and
  shown next to its requests, and included in CSV export. A title can hint at content, so Settings has an off switch ("שמות שיחות");
  when off, new names are dropped by the collector before storage. Transcripts (`transcript_path`) are never read.
- Status line relay script (`~/.claude/geeknet-statusline.ps1|.sh`): contains the loopback collector token (same token that is
  already in `~/.claude/settings.json`); file mode 0600 on Unix; posts only to 127.0.0.1; the collector keeps only the plan
  windows, conversation name, model id and client version from the posted JSON (cwd, paths, git data are discarded).
- Account e-mail (`user.email` from Claude Code telemetry) is stored locally only to tell subscriptions apart.

- Browser extension (v0.2.1): host permissions stay the four AI sites only. It reports that a message was sent (Enter in the
  message box or a click on the site's send button) and the model name shown; it never reads the message text, cookies, storage or
  responses. Native messaging host = the app's own exe started with `chrome-extension://<fixed id>/`; any other origin exits with
  code 2. Registration is per user (HKCU) for Chrome and Edge. The manifest carries only a public key (fixed ID); no private key
  exists in the repo or is needed.

## Business layer (schema v7, 2026-12-14)
- **ON/OFF gate**: `POST /hooks/claude/gate` requires the collector bearer token and refuses any `Origin` (same rules as every
  collector route); unauthenticated stop/block endpoints do not exist. The gateway matches a request to a subscription only by
  the SHA-256 of its API key (`accounts.key_hash`); the key itself stays in the OS credential store and is never stored or logged.
- **First-prompt titles**: from the `UserPromptSubmit` hook only the first 400 characters are held in memory, redacted with
  `geeknet_core::redact`, cut to 60 characters and stored only while the conversation has no better name. Off switch:
  Settings → נתונים וגיבוי. The prompt is never logged and never stored in full. Test: `first_prompt_names_an_unnamed_conversation_redacted_and_only_once`.
- **Links**: "open conversation" opens only `https://` URLs on claude.ai, chatgpt.com, gemini.google.com, grok.com, x.com and
  aistudio.google.com (`safe_open_url`, test `open_urls_are_restricted`).
- **Logos**: PNG/JPEG only, magic bytes and declared type must agree, ≤512 KB, 1–4000 px (`logo_validation_rejects_bad_files`).
- **Reports**: HTML is built with escaping of every field (`report::esc`); the in-app preview iframe is `sandbox=""` (no scripts).
  PDF printing uses the system Edge/Chrome headless with a temporary profile; only the app's own child process is killed on timeout.
- **Exchange rate**: one fixed official URL (Bank of Israel SDMX); rates outside (0, 100] are rejected; failures are shown, never 0.
- **News and offers** (2026-12-25): one fixed https address (`offers::FEED_URL`), GET only, no redirects, at most 256 KB, no
  cookies or identifiers (the host sees the computer's IP address, as with any download). No key in the app; the list is
  public and is data only: each entry is validated and bad ones are skipped, texts are shown as plain text, and an older or
  unreadable file never replaces the last good list. A link must be https on a plain ASCII host name (no user name, port, IP
  or punycode); it opens only on a click, by offer id, from the checked list, and its host name is shown on the button.
- **Roles**: approving hours, waivers, delivery and issuing reports check the actor's role (`actor_roles` setting; single owner by default).
- **Audit**: power changes, attribution links, renames, assignments, approvals, corrections, waivers, rates and reports are written
  to the audit log with actor and time.
