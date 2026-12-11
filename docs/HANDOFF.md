# Handoff — 2026-12-11

Branch: `feat/windows-foundation` (repo `calltech513971754-glitch/geeknet-cashie`, public). `main` is still empty; nothing merged.

## State
Rust workspace (`crates/core`, `crates/collector`, `crates/launcher`, `apps/desktop/src-tauri`), React UI (`apps/desktop/src`),
Chrome extension (`extension/`), CI (`.github/workflows/ci.yml`), docs (`docs/`). See README for commands.

## Verified
Local Linux container: 43 Rust tests + 5 UI tests pass, clippy clean; real app run under Xvfb (collector 401/403, launch + stop of a
managed process via the UI, outsider process untouched). Screenshots in `qa-evidence/screens`. Windows: see `docs/QA_REPORT.md` (CI).

## Decisions
Tauri 2 stable; Native Messaging for the extension; observations/requests/billing separation; empty price catalog; no updater until a key exists.

## Blockers needing the owner
1. Real Windows 11 install test (download CI artifact, follow docs/SETUP_WINDOWS_HE.md).
2. API keys for live connection checks (entered in the app only, never in chat).
3. Updater signing key + code-signing certificate (docs/RELEASE_AND_UPDATE.md).
4. Original GeekNet logo file (UI shows a marked temporary text logo).

## Next steps
API gateway for OpenAI/Gemini/xAI/Anthropic with atomic budget preflight; OpenAI/Anthropic admin usage import into billing_records;
verified live-site selectors for the extension; device pairing; WSL/Docker managed-container stop; PDF export; pre-migration auto-backup;
tray state reflecting collector health; CPU/RAM soak measurement on Windows.
