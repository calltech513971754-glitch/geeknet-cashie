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
