# Changelog
All notable changes. Format: Keep a Changelog; versions: SemVer.

## [0.1.0] - unreleased
### Added
- Core: usage normalization for Anthropic, Claude Code OTel, OpenAI Chat/Responses, Gemini, xAI; SQLite store with migrations,
  idempotent ingest and cross-source de-duplication; dated price catalog; budgets with atomic reservations; anomaly rules; redaction; CSV export.
- Collector: authenticated loopback OTLP/HTTP JSON receiver with backpressure; Claude Code settings merge with backup and conflict detection.
- Launcher: managed process trees with Job Objects (Windows) and process groups (Unix).
- Desktop: Tauri 2 app, tray, keyring-backed accounts, free connection checks, managed runs, kill switch, demo mode, Hebrew RTL UI.
- Chrome MV3 extension and native messaging host (visible model name only).
- CI for Windows/Ubuntu/macOS tests and unsigned bundles.
