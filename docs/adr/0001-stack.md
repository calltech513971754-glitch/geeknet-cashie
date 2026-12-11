# ADR 0001 — Stack: Tauri 2 + Rust + React/TS + SQLite
Status: accepted (2026-12-11)

Context: repo was empty. Spec default is Tauri/Rust, React/TS, SQLite, Chrome MV3. Needs Windows 11 first, mac/Linux later, OS-level
process control and credential storage, low idle footprint.

Decision: Tauri 2.13 (stable line; 3.x is alpha), Rust workspace (`core`, `collector`, `launcher`, desktop), React 19 + Vite, rusqlite (bundled SQLite),
keyring 3.x (Windows Credential Manager / macOS Keychain / Secret Service), axum for the loopback collector, reqwest(rustls) for checks.

Consequences: one codebase for 3 OSes; Windows specifics isolated behind `cfg(windows)`; WebView2 required on Windows (present on Windows 11).
