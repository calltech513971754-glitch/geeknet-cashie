# Build, signing, release and update

Current state (v0.1.2): CI builds **unsigned** NSIS/MSI installers as workflow artifacts (14-day retention). No release is published.
The app contains the Tauri updater, but it is **switched on only in builds whose config carries an updater public key** — the
release workflow adds it. CI builds have none, so their Updates screen honestly says "not configured".

## How a signed update reaches users (automatic since 0.1.3)
1. A change is merged/pushed to `main` (the owner's OK is the merge; feature branches never release).
2. `.github/workflows/release.yml` runs on that push: checks the signing key, computes the next version
   (MAJOR.MINOR from `tauri.conf.json`, PATCH = one above the highest existing `vMAJOR.MINOR.*` tag), runs tests and
   builds the NSIS installer. A second job on a clean machine signs the update, checks it the way the app does
   (`.github/scripts/check-update.mjs`), writes `latest.json` with the text of `docs/WHATS_NEW.md` and **publishes** release `vX.Y.Z`.
3. Installed apps check on start (after 20 s) and every 30 minutes (Updates → "install automatically", on by default). When a
   signed update exists and no managed agent is running, it downloads, verifies the signature (`requireSignedVersion`) and
   installs over the existing app in passive mode.
4. Nothing is overwritten: same app identifier (`net.geeknet.cashier`) → same data folder; keys stay in the OS credential
   store; the database is snapshotted to `backups/` before any schema migration; migrations only add.
5. Builds made before the signing key existed (e.g. 0.1.0 from CI artifacts) have no updater: install the first signed
   release once by hand; from then on updates are automatic.

## One-time setup (owner's machine)
1. Generate the updater key pair: `npx @tauri-apps/cli signer generate -w %USERPROFILE%\.tauri\geeknet-cashier.key`
   (keep the private key offline, back it up; losing it means installed apps cannot accept new updates).
2. GitHub → Settings → Secrets and variables → Actions (or `gh secret set` / `gh variable set`):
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
