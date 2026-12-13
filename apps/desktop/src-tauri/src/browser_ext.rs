//! Browser extension for the AI websites (ChatGPT, Claude, Gemini, Grok): one-click setup on Windows.
//!
//! The extension files are embedded in the app and written to a fixed folder; the app's own exe is
//! registered as the Chrome/Edge native messaging host (started with a `chrome-extension://` origin,
//! see `native_host_main`). Only the current user's registry is touched (HKCU). The extension ID is
//! fixed by the public `key` in its manifest, so only this extension may talk to the host.
//! Chrome does not allow an app to install an unpacked extension by itself: the user loads the
//! folder once in chrome://extensions (Developer mode → Load unpacked). Unverified on live sites.

use serde_json::{json, Value};
use std::path::PathBuf;

pub const HOST_NAME: &str = "net.geeknet.cashier";
/// Derived from the public key in extension/manifest.json (sha256 → a-p).
pub const EXTENSION_ID: &str = "klaanbbibcmogjdbfmfkndipglofofjh";

const FILES: &[(&str, &str)] = &[
    ("manifest.json", include_str!("../../../../extension/manifest.json")),
    ("src/background.js", include_str!("../../../../extension/src/background.js")),
    ("src/content.js", include_str!("../../../../extension/src/content.js")),
    ("src/sites.js", include_str!("../../../../extension/src/sites.js")),
    ("src/popup.html", include_str!("../../../../extension/src/popup.html")),
    ("src/popup.js", include_str!("../../../../extension/src/popup.js")),
];

const REG_KEYS: &[(&str, &str)] = &[
    ("Chrome", r"HKCU\Software\Google\Chrome\NativeMessagingHosts\net.geeknet.cashier"),
    ("Edge", r"HKCU\Software\Microsoft\Edge\NativeMessagingHosts\net.geeknet.cashier"),
];

pub fn base_dir() -> Option<PathBuf> {
    let la = std::env::var_os("LOCALAPPDATA").or_else(|| std::env::var_os("HOME"))?;
    Some(PathBuf::from(la).join("GeekNet_Cashier"))
}

pub fn extension_dir() -> Option<PathBuf> {
    base_dir().map(|d| d.join("browser-extension"))
}

fn host_manifest_path() -> Option<PathBuf> {
    base_dir().map(|d| d.join(format!("{HOST_NAME}.json")))
}

pub fn host_manifest(exe: &std::path::Path) -> Value {
    json!({
        "name": HOST_NAME,
        "description": "GeekNet_Cashier native host",
        "path": exe.to_string_lossy(),
        "type": "stdio",
        "allowed_origins": [format!("chrome-extension://{EXTENSION_ID}/")]
    })
}

/// Write the extension files and the host manifest; register the host for Chrome and Edge.
pub fn setup() -> Result<Value, String> {
    let dir = extension_dir().ok_or("LOCALAPPDATA not found")?;
    for (rel, content) in FILES {
        let p = dir.join(rel);
        if let Some(parent) = p.parent() {
            std::fs::create_dir_all(parent).map_err(|e| e.to_string())?;
        }
        std::fs::write(&p, content).map_err(|e| e.to_string())?;
    }
    let exe = std::env::current_exe().map_err(|e| e.to_string())?;
    let mpath = host_manifest_path().ok_or("LOCALAPPDATA not found")?;
    std::fs::write(&mpath, serde_json::to_vec_pretty(&host_manifest(&exe)).map_err(|e| e.to_string())?).map_err(|e| e.to_string())?;
    let registered = register(&mpath.to_string_lossy());
    Ok(json!({
        "folder": dir.to_string_lossy(),
        "extension_id": EXTENSION_ID,
        "registered": registered,
        "manifest": mpath.to_string_lossy(),
    }))
}

/// After an app update: bring an already set-up extension folder up to the bundled version.
/// Chrome loads the new files the next time the browser (or the extension) is reloaded.
pub fn refresh_if_installed() {
    if !installed() {
        return;
    }
    let Some(dir) = extension_dir() else { return };
    for (rel, content) in FILES {
        let p = dir.join(rel);
        if std::fs::read_to_string(&p).ok().as_deref() != Some(*content) {
            if let Some(parent) = p.parent() {
                let _ = std::fs::create_dir_all(parent);
            }
            let _ = std::fs::write(&p, content);
        }
    }
}

/// Point Chrome's and Edge's native messaging registry entries (current user) at the manifest.
#[cfg(windows)]
fn register(manifest: &str) -> Vec<&'static str> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    REG_KEYS
        .iter()
        .filter(|(_, key)| {
            std::process::Command::new("reg")
                .args(["add", key, "/ve", "/t", "REG_SZ", "/d", manifest, "/f"])
                .creation_flags(CREATE_NO_WINDOW)
                .output()
                .map(|o| o.status.success())
                .unwrap_or(false)
        })
        .map(|(browser, _)| *browser)
        .collect()
}

#[cfg(not(windows))]
fn register(_manifest: &str) -> Vec<&'static str> {
    let _ = REG_KEYS;
    vec![]
}

/// Is the host registered with a manifest pointing at this exe?
pub fn installed() -> bool {
    let (Some(m), Ok(exe)) = (host_manifest_path(), std::env::current_exe()) else { return false };
    std::fs::read_to_string(m)
        .ok()
        .and_then(|s| serde_json::from_str::<Value>(&s).ok())
        .is_some_and(|v| v.get("path").and_then(|p| p.as_str()) == Some(exe.to_string_lossy().as_ref()))
        && extension_dir().is_some_and(|d| d.join("manifest.json").exists())
}

/// Native messaging mode: Chrome/Edge start the app exe with the caller origin as the first argument.
/// Reads framed messages on stdin, forwards them to the running app's collector, answers on stdout.
pub fn native_host_main(origin: &str) -> i32 {
    if origin != format!("chrome-extension://{EXTENSION_ID}/") {
        return 2;
    }
    let token = keyring::Entry::new("GeekNet_Cashier", "collector-token").and_then(|e| e.get_password()).ok();
    let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "this-pc".into());
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    while let Ok(Some(msg)) = geeknet_collector::native::read_frame(&mut input) {
        let reply = geeknet_collector::native::handle_message(&msg, token.as_deref(), &machine, geeknet_collector::DEFAULT_PORT);
        if geeknet_collector::native::write_frame(&mut output, &reply).is_err() {
            break;
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;
    use sha2::{Digest, Sha256};

    #[test]
    fn extension_id_matches_manifest_key() {
        let m: Value = serde_json::from_str(FILES[0].1).unwrap();
        let key = m["key"].as_str().unwrap();
        use base64::Engine;
        let der = base64::engine::general_purpose::STANDARD.decode(key).unwrap();
        let h = hex::encode(Sha256::digest(&der));
        let id: String = h[..32].chars().map(|c| (b'a' + c.to_digit(16).unwrap() as u8) as char).collect();
        assert_eq!(id, EXTENSION_ID);
        let hm = host_manifest(std::path::Path::new("C:/x/GeekNet_Cashier.exe"));
        assert_eq!(hm["allowed_origins"][0], format!("chrome-extension://{EXTENSION_ID}/"));
        assert_eq!(hm["name"], HOST_NAME);
    }

    #[test]
    fn foreign_origin_is_refused() {
        assert_eq!(native_host_main("chrome-extension://aaaaaaaaaaaaaaaaaaaaaaaaaaaaaaaa/"), 2);
    }
}
