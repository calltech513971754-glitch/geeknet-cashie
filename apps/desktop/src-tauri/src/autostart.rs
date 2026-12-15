//! Start with Windows: one value under the current user's `Run` key (no admin, no scheduled task).
//! Windows also keeps a per-entry on/off flag under `StartupApproved\Run` (the Task Manager
//! "Startup apps" switch); we read it so the toggle shows the real state, and clear it on enable.

/// Value name in the Run key.
#[cfg_attr(not(windows), allow(dead_code))]
pub const NAME: &str = "GeekNet_Cashier";
/// Argument added to the Run command: the app starts hidden in the tray.
pub const ARG: &str = "--autostart";
/// Store setting: set once the first-run default (on) has been applied.
pub const SETTING_INIT: &str = "autostart_initialized";

/// `Some(true/false)` = real registry state; `None` = not supported on this OS.
#[cfg(windows)]
pub fn enabled() -> Option<bool> {
    use winreg::enums::HKEY_CURRENT_USER;
    use winreg::RegKey;
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let present = hk
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run")
        .and_then(|k| k.get_value::<String, _>(NAME))
        .is_ok();
    if !present {
        return Some(false);
    }
    // StartupApproved: first byte even (02/06) = on, odd (03/07) = turned off in Task Manager.
    let off = hk
        .open_subkey(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run")
        .and_then(|k| k.get_raw_value(NAME))
        .map(|v| v.bytes.first().is_some_and(|b| b & 1 == 1))
        .unwrap_or(false);
    Some(!off)
}

#[cfg(windows)]
pub fn set(on: bool) -> Result<(), String> {
    use winreg::enums::{HKEY_CURRENT_USER, KEY_SET_VALUE};
    use winreg::RegKey;
    let hk = RegKey::predef(HKEY_CURRENT_USER);
    let (run, _) = hk.create_subkey(r"Software\Microsoft\Windows\CurrentVersion\Run").map_err(|e| e.to_string())?;
    if on {
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        run.set_value(NAME, &command(&exe.to_string_lossy())).map_err(|e| e.to_string())?;
        // An earlier "off" in Task Manager would keep it disabled: remove that flag.
        if let Ok(k) = hk.open_subkey_with_flags(r"Software\Microsoft\Windows\CurrentVersion\Explorer\StartupApproved\Run", KEY_SET_VALUE) {
            let _ = k.delete_value(NAME);
        }
    } else {
        match run.delete_value(NAME) {
            Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.to_string()),
            _ => {}
        }
    }
    Ok(())
}

#[cfg(not(windows))]
pub fn enabled() -> Option<bool> {
    None
}

#[cfg(not(windows))]
pub fn set(_on: bool) -> Result<(), String> {
    Err("הפעלה אוטומטית נתמכת רק ב־Windows".into())
}

/// The Run value: quoted exe path (paths with spaces) plus the hidden-start flag.
#[cfg_attr(not(windows), allow(dead_code))]
pub fn command(exe: &str) -> String {
    format!("\"{exe}\" {ARG}")
}

/// Started by Windows at sign-in (not by the user).
pub fn launched_at_login(args: &[String]) -> bool {
    args.iter().any(|a| a == ARG)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn command_quotes_path() {
        assert_eq!(command(r"C:\Users\A B\GeekNet_Cashier.exe"), r#""C:\Users\A B\GeekNet_Cashier.exe" --autostart"#);
    }

    #[test]
    fn detects_login_launch() {
        assert!(launched_at_login(&["x.exe".into(), ARG.into()]));
        assert!(!launched_at_login(&["x.exe".into()]));
    }
}
