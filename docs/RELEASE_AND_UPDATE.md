# Build, signing, release and update

Current state (v0.1.0): CI builds **unsigned** NSIS/MSI installers as workflow artifacts (14-day retention). No release is published.
Auto-update is **not enabled** in the app (the Updates screen says so) because no updater signing key exists yet.

## To enable signed updates (owner action required)
1. Generate an updater key pair: `npx tauri signer generate -w ~/.tauri/geeknet-cashier.key` (keep the private key offline).
2. Add GitHub Secrets: `TAURI_SIGNING_PRIVATE_KEY`, `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
3. Put the **public** key in `tauri.conf.json` → `plugins.updater.pubkey`, add `tauri-plugin-updater`, set `endpoints` to an HTTPS
   `latest.json` (e.g. GitHub Releases), and `bundle.createUpdaterArtifacts: true`.
4. Add a `release` workflow triggered only by a `v*` tag on `main`, which builds, signs, and drafts a GitHub Release (manual publish).
5. Updater verifies the signature before install; a bad signature or partial download is rejected by the plugin.

## Windows Authenticode (separate from updater signing)
Needs a code-signing certificate (OV/EV or Azure Trusted Signing). Until then installers are unsigned and SmartScreen warns.
Never mark a build as signed and never disable signature checks to make a demo work.

## Versioning and compatibility
SemVer; `CHANGELOG.md`. DB schema version = SQLite `user_version`; the app refuses to open a DB newer than it knows (downgrade guard).
Before migrations the app should back up (manual "Backup now" exists; automatic pre-migration backup is planned).
Rollback = install previous version + restore the matching backup; irreversible migrations are not undone by a button.
No silent restart: updates must be user-scheduled and must not interrupt managed runs (to implement with the updater).
