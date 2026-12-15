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
    write_host_status("started", None);
    let token = keyring::Entry::new("GeekNet_Cashier", "collector-token").and_then(|e| e.get_password()).ok();
    let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "this-pc".into());
    let mut input = std::io::stdin().lock();
    let mut output = std::io::stdout().lock();
    while let Ok(Some(msg)) = geeknet_collector::native::read_frame(&mut input) {
        let port = collector_port().unwrap_or(geeknet_collector::DEFAULT_PORT);
        let reply = geeknet_collector::native::handle_message(&msg, token.as_deref(), &machine, port);
        let result = host_result(&reply);
        write_host_status(&result, msg.get("host").and_then(|h| h.as_str()));
        if geeknet_collector::native::write_frame(&mut output, &reply).is_err() {
            break;
        }
    }
    0
}

/// Short result for the status file. "ok" only when the collector stored something: a page that was
/// open but whose model label was not found is answered `ok` by the host, yet nothing was counted, and
/// the app must not show that as counted (seen on the owner's PC 2026-12-15: "נספר" with no rows).
fn host_result(reply: &Value) -> String {
    if reply.get("ok").and_then(|v| v.as_bool()) != Some(true) {
        return reply.get("error").and_then(|e| e.as_str()).unwrap_or("error").to_string();
    }
    if reply.get("ingested").and_then(|v| v.as_bool()) == Some(true) { "ok".into() } else { "not_counted".into() }
}

fn host_status_path() -> Option<PathBuf> {
    base_dir().map(|d| d.join("native-host-status.json"))
}

fn port_file() -> Option<PathBuf> {
    base_dir().map(|d| d.join("collector-port"))
}

/// The app writes its live collector port here, so the host reaches it even when the default port
/// was taken and the collector moved.
pub fn write_collector_port(port: u16) {
    if let Some(p) = port_file() {
        let _ = std::fs::create_dir_all(p.parent().unwrap_or(std::path::Path::new(".")));
        let _ = std::fs::write(p, port.to_string());
    }
}

fn collector_port() -> Option<u16> {
    std::fs::read_to_string(port_file()?).ok()?.trim().parse().ok()
}

/// Last contact from the browser (no content, no token): proves the extension is loaded somewhere
/// and says whether forwarding worked. `result` is "started", "ok" or a short error code.
fn write_host_status(result: &str, host: Option<&str>) {
    let Some(p) = host_status_path() else { return };
    let mut v: Value = std::fs::read_to_string(&p).ok().and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_else(|| json!({}));
    let now = chrono::Utc::now().to_rfc3339();
    v["last_contact_at"] = json!(now);
    if result != "started" {
        v["last_result"] = json!(result);
        v["last_message_at"] = json!(now);
        if let Some(h) = host {
            v["last_host"] = json!(h);
        }
        let n = v.get("contacts").and_then(|n| n.as_i64()).unwrap_or(0);
        v["contacts"] = json!(n + 1);
        if result == "ok" {
            let n = v.get("counted").and_then(|n| n.as_i64()).unwrap_or(0);
            v["counted"] = json!(n + 1);
            v["last_counted_at"] = json!(now);
        }
    }
    let _ = std::fs::write(&p, serde_json::to_vec_pretty(&v).unwrap_or_default());
}

/// Browser profiles (Chrome and Edge) where the extension is loaded, read-only from each profile's
/// own Preferences files; only our extension's entry is looked at (path, enabled state).
fn profiles_with_extension() -> Vec<Value> {
    let Some(la) = std::env::var_os("LOCALAPPDATA") else { return vec![] };
    let la = PathBuf::from(la);
    let roots = [("Chrome", la.join("Google").join("Chrome").join("User Data")), ("Edge", la.join("Microsoft").join("Edge").join("User Data"))];
    let mut out = vec![];
    for (browser, root) in roots {
        let Ok(rd) = std::fs::read_dir(&root) else { continue };
        for e in rd.flatten() {
            let dir = e.path();
            if !dir.join("Preferences").is_file() {
                continue;
            }
            let profile_name = std::fs::read_to_string(dir.join("Preferences"))
                .ok()
                .and_then(|s| serde_json::from_str::<Value>(&s).ok())
                .and_then(|v| v.pointer("/profile/name").and_then(|n| n.as_str()).map(String::from));
            let mut entry: Option<Value> = None;
            for f in ["Secure Preferences", "Preferences"] {
                let Some(v) = std::fs::read_to_string(dir.join(f)).ok().and_then(|s| serde_json::from_str::<Value>(&s).ok()) else { continue };
                if let Some(x) = v.pointer(&format!("/extensions/settings/{EXTENSION_ID}")) {
                    entry = Some(x.clone());
                    break;
                }
            }
            let folder = dir.file_name().map(|n| n.to_string_lossy().to_string()).unwrap_or_default();
            let loaded = entry.is_some();
            let disabled = entry.as_ref().and_then(|x| x.get("disable_reasons")).is_some_and(|d| match d {
                Value::Array(a) => !a.is_empty(),
                Value::Number(n) => n.as_i64().unwrap_or(0) != 0,
                _ => false,
            }) || entry.as_ref().and_then(|x| x.get("state")).and_then(|s| s.as_i64()) == Some(0);
            let path = entry.as_ref().and_then(|x| x.get("path")).and_then(|p| p.as_str()).map(String::from);
            out.push(json!({ "browser": browser, "profile": folder, "name": profile_name, "loaded": loaded, "disabled": loaded && disabled, "path": path }));
        }
    }
    out
}

#[cfg(windows)]
fn registered_browsers() -> Vec<&'static str> {
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    REG_KEYS
        .iter()
        .filter(|(_, key)| std::process::Command::new("reg").args(["query", key, "/ve"]).creation_flags(CREATE_NO_WINDOW).output().map(|o| o.status.success()).unwrap_or(false))
        .map(|(b, _)| *b)
        .collect()
}

#[cfg(not(windows))]
fn registered_browsers() -> Vec<&'static str> {
    vec![]
}

/// Everything the settings card needs to show the real state of the extension route.
pub fn status() -> Value {
    let host = host_status_path().and_then(|p| std::fs::read_to_string(p).ok()).and_then(|s| serde_json::from_str::<Value>(&s).ok());
    json!({
        "folder": extension_dir().map(|d| d.to_string_lossy().to_string()),
        "files_present": extension_dir().is_some_and(|d| d.join("manifest.json").exists()),
        "installed": installed(),
        "registered": registered_browsers(),
        "extension_id": EXTENSION_ID,
        "host": host,
        "profiles": profiles_with_extension(),
    })
}

#[cfg(test)]
mod tests {
    #[test]
    fn host_result_ok_only_when_stored() {
        use serde_json::json;
        assert_eq!(super::host_result(&json!({"ok": true, "ingested": true})), "ok");
        assert_eq!(super::host_result(&json!({"ok": true, "ingested": false, "reason": "collection_failure_not_ingested"})), "not_counted");
        assert_eq!(super::host_result(&json!({"ok": false, "error": "app_not_running"})), "app_not_running");
        assert_eq!(super::host_result(&json!({})), "error");
    }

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
