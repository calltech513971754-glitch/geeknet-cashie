//! Google's native Gemini desktop app for Windows (Electron, installed per user under
//! `%LOCALAPPDATA%\Google\Gemini`). Checked on a real install (1.27.4, 2026-12-16): it keeps no
//! local usage or message record (its profile folder holds only Chromium internals, sign-in data
//! and logs), it runs its own Chromium so the Chrome extension never sees it, and Google documents
//! no telemetry export for it. So usage in this app is NOT measurable: we only detect that it is
//! installed, to tell the user why nothing is counted. Nothing in its folders is opened.

use std::path::PathBuf;

pub fn default_exe_path() -> Option<PathBuf> {
    let local = std::env::var_os("LOCALAPPDATA").filter(|a| !a.is_empty())?;
    Some(PathBuf::from(local).join("Google").join("Gemini").join("Gemini.exe"))
}

/// The Gemini desktop app is installed for this Windows user.
pub fn present() -> bool {
    default_exe_path().is_some_and(|p| p.is_file())
}

#[cfg(test)]
mod tests {
    #[test]
    fn path_is_under_local_appdata() {
        if let Some(p) = super::default_exe_path() {
            assert!(p.ends_with("Google/Gemini/Gemini.exe") || p.ends_with("Google\\Gemini\\Gemini.exe"));
        }
    }
}
