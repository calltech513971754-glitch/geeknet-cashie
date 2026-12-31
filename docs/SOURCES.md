# Sources checked (2026-12-11)

| Topic | URL | What was verified |
|---|---|---|
| Claude Code telemetry | https://code.claude.com/docs/en/monitoring-usage | `CLAUDE_CODE_ENABLE_TELEMETRY`, `OTEL_*` exporter vars incl. `http/json`; `claude_code.api_request` attrs (`input_tokens`, `output_tokens`, `cache_read_tokens`, `cache_creation_tokens`, `cost_usd`, `duration_ms`, `request_id`, `model`); `session.id`; exporter vars ignored in project `.claude/settings.json`; prompt content gated off by default |
| Gemini usage | https://ai.google.dev/api/generate-content | `promptTokenCount` includes cached; `thoughtsTokenCount` separate; `totalTokenCount` = prompt + toolUsePrompt + thoughts + candidates; `modelVersion`, `responseId` |
| xAI chat usage | https://docs.grok.com/developers/rest-api-reference/inference/chat-completions | example: total 135 = prompt 32 + completion 9 + reasoning 94 → reasoning separate from completion; `prompt_tokens_details.cached_tokens` |
| xAI key info | https://docs.grok.com/developers/rest-api-reference/inference/other | `GET /v1/api-key` returns key metadata (pricing of the call not stated) |
| xAI base | https://docs.grok.com/overview | base `https://api.x.ai/v1`, OpenAI-SDK compatible |
| OpenAI reference | https://developers.openai.com/api/reference/ | Administration endpoints need an Admin API key; Usage/Costs listed under Administration. Usage field shapes NOT shown on that page — Chat/Responses field semantics (cached ⊂ prompt, reasoning ⊂ completion) are from prior knowledge, **re-verify** |
| Anthropic usage fields | not fetched (host not reachable here) | `input_tokens` excludes cache read/creation — from prior knowledge, **re-verify**; admin usage-report path **re-verify** |
| Tauri | crates.io index | tauri 2.13.0, tauri-build 2.8.0 latest stable (3.x is alpha) |
| GitHub Actions | git tags | checkout v7.0.1, setup-node v7.2.0, rust-cache v2.9.3, upload-artifact v7.0.2 pinned by SHA |
| Prices (checked 2026-12-11) | platform.claude.com/en/docs/about-claude/pricing · developers.openai.com/api/docs/pricing · ai.google.dev/gemini-api/docs/pricing · docs.grok.com/developers/pricing | seeded into `crates/core/src/price_seed.rs`, one source URL per row |
| Claude Code hooks (checked 2026-12-11) | code.claude.com/docs/en/hooks | `"type":"http"` hooks POST the hook input JSON (`session_id`, `cwd`, …); `SessionStart` cannot block; header env interpolation only via `allowedEnvVars` |
| Claude Code status line (checked 2026-12-12) | code.claude.com/docs/en/statusline | stdin JSON: `rate_limits.five_hour/seven_day.used_percentage` (0-100) + `resets_at` (epoch s), only for claude.ai Pro/Max/Ultra and only after the first API response, windows may be absent and are dropped after reset; `rate_limits.spend_limit` (gateway); `session_name` (custom or AI title); `session_id`; Windows runs the command via Git Bash or PowerShell → forward slashes, `powershell -NoProfile -File` |
| Claude Code OTEL standard attributes (checked 2026-12-12) | code.claude.com/docs/en/monitoring-usage | `user.account_uuid`, `user.account_id`, `organization.id` (when authenticated), `user.email` (when available); no plan/tier attribute |
| Codex CLI plan limits (checked 2026-12-12) | community/3rd-party only | 5-hour/weekly limits shown by `/status`, read by third-party tools from session files or a private ChatGPT backend API → not used (no official source) |
| Claude Code install (checked 2026-12-11) | code.claude.com/docs/en/setup | Windows PowerShell: `irm https://claude.ai/install.ps1 \| iex`; the Claude desktop app does not put `claude` on PATH |
| Gemini CLI base URL | developers.cloudflare.com/ai-gateway/integrations/coding-agents/gemini-cli/ | `GOOGLE_GEMINI_BASE_URL` (third-party doc, **re-verify**); `XAI_BASE_URL` is not a standard variable — xAI clients set `base_url` themselves |
