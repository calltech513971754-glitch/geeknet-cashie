# Build, signing, release and update

Current state (v0.1.2): CI builds **unsigned** NSIS/MSI installers as workflow artifacts (14-day retention). No release is published.
The app contains the Tauri updater, but it is **switched on only in builds whose config carries an updater public key** — the
release workflow adds it. CI builds have none, so their Updates screen honestly says "not configured".

## How a signed update reaches users
1. Owner merges to `main` and pushes a tag `vX.Y.Z` equal to the app version.
2. `.github/workflows/release.yml` checks: tag is on `main`, signing key present, version matches; runs tests; builds the NSIS
   installer with `createUpdaterArtifacts`, signs the update with `TAURI_SIGNING_PRIVATE_KEY`, writes `latest.json`, and creates a
   **draft** GitHub Release.
3. Owner reviews and publishes the draft. Only then does `releases/latest/download/latest.json` point to it.
4. In the app, Updates → "Check" → "Install": refused while managed runs are active; the plugin verifies the signature
   (`requireSignedVersion: true` also blocks downgrade tricks); no automatic restart.

## Owner actions still required (blockers)
1. Generate the updater key pair locally: `npx tauri signer generate -w %USERPROFILE%\.tauri\geeknet-cashier.key` (keep the private key offline, back it up).
2. GitHub → Settings → Secrets and variables → Actions:
   - Secrets: `TAURI_SIGNING_PRIVATE_KEY` (file content), `TAURI_SIGNING_PRIVATE_KEY_PASSWORD`.
   - Variable: `GEEKNET_UPDATER_PUBKEY` (content of the `.pub` file).
3. Optional Authenticode: secrets `WINDOWS_CERTIFICATE` (base64 of the .pfx) and `WINDOWS_CERTIFICATE_PASSWORD`.
4. Note: the repository is public, so published releases are public.

## Windows Authenticode (separate from updater signing)
Needs a code-signing certificate (OV/EV or Azure Trusted Signing). Until then installers are unsigned and SmartScreen warns.
Never mark a build as signed and never disable signature checks to make a demo work.

## Versioning and compatibility
SemVer; `CHANGELOG.md`. DB schema version = SQLite `user_version`; the app refuses to open a DB newer than it knows (downgrade guard).
Before migrations the app should back up (manual "Backup now" exists; automatic pre-migration backup is planned).
Rollback = install previous version + restore the matching backup; irreversible migrations are not undone by a button.
No silent restart: updates must be user-scheduled and must not interrupt managed runs (to implement with the updater).
