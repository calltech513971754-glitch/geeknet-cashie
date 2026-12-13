# Security

Trust boundaries: UI (webview) ↔ Tauri host (typed commands only, `core:default` capability); host ↔ OS credential store;
collector (loopback) ↔ local exporters; native host ↔ Chrome extension.

- **Secrets**: API keys and the collector token are stored only via `keyring` (Windows Credential Manager, macOS Keychain,
  Secret Service). Never in SQLite, logs, exports, backups or the extension. If the store is unavailable the collector token is
  ephemeral and the UI says so; Claude Code settings are then not written (no silent plaintext fallback).
- **Collector**: binds `127.0.0.1` only; every route requires `Authorization: Bearer` (constant-time compare); any request with an
  `Origin` header is refused (blocks web pages); auth before body parsing; 4 MiB cap; bounded queue. No CORS.
- **Extension**: allowlisted hosts only; reads only the visible model label; no cookies/session tokens; native host re-validates host↔provider.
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
