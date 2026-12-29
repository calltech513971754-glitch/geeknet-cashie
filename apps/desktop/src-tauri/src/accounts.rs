//! Signing an account in again from the app, and following several Claude accounts at the same time.
//!
//! The app never sees a password or a token: it starts the maker's own sign-in program in a window of its own
//! (`claude auth login`, `codex login`, `agy`), the owner signs in there or in his browser, and the tool keeps the
//! sign-in where it always does. A Claude account that has no folder of its own gets one inside the app's data
//! folder, so that it stays signed in beside the others (`CLAUDE_CONFIG_DIR`, documented by Anthropic).

use crate::{claude_usage, codex_account, err, AppState, CmdResult};
use geeknet_collector::claude_dirs::{self, ClaudeDir};
use geeknet_core::accountwatch::Watched;
use geeknet_core::store::Store;
use serde::Serialize;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};
use tauri::{AppHandle, Emitter, Manager, State};

const SETTING_ADDED: &str = "claude_added_dirs";
const FOLDER: &str = "claude-accounts";
const MAX_ADDED: usize = 10;
/// A sign-in in the browser takes as long as it takes; after this the window is left alone and only the wait ends.
const WAIT: Duration = Duration::from_secs(15 * 60);
static SIGNING_IN: AtomicBool = AtomicBool::new(false);

/// Name of a Claude Code folder in the list of watched accounts.
pub fn place_of(d: &ClaudeDir) -> String {
    if d.is_default {
        "claude".into()
    } else {
        format!("claude:{}", d.root.to_string_lossy())
    }
}

fn added(store: &Store) -> Vec<PathBuf> {
    store.get_setting(SETTING_ADDED).ok().flatten().and_then(|s| serde_json::from_str::<Vec<String>>(&s).ok()).unwrap_or_default().into_iter().map(PathBuf::from).collect()
}

fn save_added(store: &Store, dirs: &[PathBuf]) -> CmdResult<()> {
    let v: Vec<String> = dirs.iter().map(|d| d.to_string_lossy().into_owned()).collect();
    store.set_setting(SETTING_ADDED, &serde_json::to_string(&v).map_err(err)?).map_err(err)
}

pub fn is_added(store: &Store, dir: &Path) -> bool {
    added(store).iter().any(|d| d == dir)
}

/// Only folders the app itself made: a value in a restored or edited database never points it anywhere else.
fn own_folders(store: &Store, data_dir: &Path) -> Vec<PathBuf> {
    let base = data_dir.join(FOLDER);
    added(store).into_iter().filter(|d| d.parent() == Some(base.as_path()) && d.file_name().is_some_and(|n| n.to_string_lossy().starts_with("account-"))).collect()
}

/// At start: the reader of sessions and the quota check follow the added folders too.
pub fn load(store: &Store, data_dir: &Path) {
    claude_dirs::set_added(own_folders(store, data_dir));
}

/// An e-mail that can stand as one argument of a program, also when Windows runs it through a batch file.
fn plain_email(e: &str) -> Option<&str> {
    let e = e.trim();
    let ok = e.len() <= 254 && !e.starts_with('-') && e.matches('@').count() == 1 && e.chars().all(|c| c.is_ascii_alphanumeric() || matches!(c, '@' | '.' | '_' | '-' | '+'));
    ok.then_some(e)
}

/// The maker's sign-in program: (program, arguments, Claude Code folder).
#[derive(Debug, PartialEq)]
struct SignIn {
    exe: PathBuf,
    args: Vec<String>,
    dir: Option<PathBuf>,
}

fn claude_args(email: Option<&str>) -> Vec<String> {
    let mut a: Vec<String> = ["auth", "login", "--claudeai"].map(String::from).to_vec();
    if let Some(e) = email.and_then(plain_email) {
        a.extend(["--email".to_string(), e.to_string()]);
    }
    a
}

/// Start the program in a window of its own and wait until it ends. `Ok(false)` = still open when the wait ended.
fn run(p: &SignIn, cwd: &Path) -> Result<bool, String> {
    let mut c = Command::new(&p.exe);
    c.args(&p.args).current_dir(cwd);
    match &p.dir {
        Some(d) => c.env("CLAUDE_CONFIG_DIR", d),
        None => c.env_remove("CLAUDE_CONFIG_DIR"),
    };
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0000_0010); // CREATE_NEW_CONSOLE: he sees what the program says and can type a code
    }
    let mut child = c.spawn().map_err(err)?;
    let start = Instant::now();
    while start.elapsed() < WAIT {
        if child.try_wait().map_err(err)?.is_some() {
            return Ok(true);
        }
        std::thread::sleep(Duration::from_millis(500));
    }
    Ok(false)
}

fn next_folder(data_dir: &Path) -> CmdResult<PathBuf> {
    let base = data_dir.join(FOLDER);
    std::fs::create_dir_all(&base).map_err(err)?;
    let d = base.join(format!("account-{}", uuid::Uuid::new_v4().simple()));
    std::fs::create_dir(&d).map_err(err)?;
    Ok(d)
}

#[derive(Debug, Serialize)]
pub struct Lost {
    key: String,
    #[serde(flatten)]
    who: Watched,
}

/// Accounts that were found signed out and that he did not close yet.
#[tauri::command]
pub fn lost_accounts(state: State<AppState>) -> CmdResult<Vec<Lost>> {
    let l = state.live_store()?.lost_accounts().map_err(err)?;
    Ok(l.into_iter().map(|who| Lost { key: who.key(), who }).collect())
}

#[tauri::command]
pub fn lost_account_seen(state: State<AppState>, key: String, forget: bool) -> CmdResult<()> {
    state.live_store()?.lost_account_seen(&key, forget).map_err(err)
}

/// Sign in again (`place` = where it was), or add a Claude account beside the others (`place` = none).
/// Answers when the sign-in window was closed: `{state: "ok" | "not_signed_in" | "waiting" | "other_account" | "already", email}`.
#[tauri::command]
pub async fn connect_account(app: AppHandle, provider: String, place: Option<String>, email: Option<String>) -> CmdResult<Value> {
    if app.state::<AppState>().inner.lock().map_err(err)?.demo {
        return Err("במצב הדגמה לא מחברים חשבון".into());
    }
    if SIGNING_IN.swap(true, Ordering::SeqCst) {
        return Err("חלון התחברות כבר פתוח. אפשר לסיים בו ואז לנסות שוב".into());
    }
    let r = tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let r = connect(&app, &st, &provider, place.as_deref(), email.as_deref());
        let _ = app.emit("accounts-changed", ());
        let _ = app.emit("data-changed", ());
        r
    })
    .await
    .map_err(err);
    SIGNING_IN.store(false, Ordering::SeqCst);
    r?
}

fn connect(app: &AppHandle, st: &AppState, provider: &str, place: Option<&str>, email: Option<&str>) -> CmdResult<Value> {
    let store = st.live_store()?;
    let data_dir = st.inner.lock().map_err(err)?.data_dir.clone();
    let done = match provider {
        "anthropic" => {
            let exe = claude_usage::find_claude(None).ok_or("Claude Code לא נמצא במחשב הזה. אחרי ההתקנה שלו אפשר לחבר כאן חשבון")?;
            let known = claude_dirs::config_dirs().into_iter().find(|d| place == Some(place_of(d).as_str()));
            // the folder it was in now belongs to another account: this one gets its own, so that both stay connected
            let taken = known.as_ref().is_some_and(|d| {
                let now = d.account().email;
                store.watched_accounts().is_ok_and(|w| w.iter().any(|w| w.connected && w.place == place_of(d)))
                    && email.is_some_and(|e| !now.as_deref().is_some_and(|n| n.eq_ignore_ascii_case(e)))
            });
            let (dir, new) = match known.filter(|_| !taken) {
                Some(d) => ((!d.is_default).then_some(d.root), None),
                None if place == Some("claude") && !taken => (None, None),
                None => {
                    if own_folders(&store, &data_dir).len() >= MAX_ADDED {
                        return Err(format!("אפשר להוסיף עד {MAX_ADDED} חשבונות"));
                    }
                    let d = next_folder(&data_dir)?;
                    (Some(d.clone()), Some(d))
                }
            };
            let p = SignIn { exe: exe.clone(), args: claude_args(email), dir: dir.clone() };
            let ended = run(&p, &data_dir)?;
            let auth = claude_usage::auth_of(&exe, &data_dir, dir.as_deref());
            let mut signed = auth.as_ref().is_some_and(|a| a.logged_in);
            // the browser was still signed in to an account that is connected here already: a second folder adds nothing
            if let (Some(d), Some(e)) = (new.as_ref().filter(|_| signed), auth.as_ref().and_then(|a| a.email.as_deref())) {
                // the folder's own answer decides: a state file can name an account that was signed out since
                let here = claude_dirs::config_dirs().into_iter().filter(|c| c.root != *d).any(|c| {
                    let dir = (!c.is_default).then_some(c.root.as_path());
                    claude_usage::auth_of(&exe, &data_dir, dir).is_some_and(|a| a.logged_in && a.email.is_some_and(|x| x.eq_ignore_ascii_case(e)))
                });
                if here {
                    let _ = claude_usage::run_capture_in(&exe, &["auth", "logout"], &data_dir, Duration::from_secs(30), Some(d));
                    let _ = std::fs::remove_dir_all(d);
                    return Ok(json!({"state": "already", "email": e}));
                }
            }
            if let Some(d) = new {
                if signed || !ended || auth.is_none() {
                    let mut all = own_folders(&store, &data_dir);
                    all.push(d);
                    save_added(&store, &all)?;
                    claude_dirs::set_added(all);
                } else {
                    let _ = std::fs::remove_dir_all(&d); // our own empty folder, made a moment ago
                }
            }
            if signed {
                // a check that already runs may have passed this folder before the sign-in
                let start = Instant::now();
                while st.claude_usage_busy.load(Ordering::SeqCst) && start.elapsed() < Duration::from_secs(180) {
                    std::thread::sleep(Duration::from_millis(300));
                }
                let v = crate::claude_usage_run(st, app, false);
                // the check itself can still say that this folder has to sign in
                let at = dir.map_or("claude".into(), |root| place_of(&ClaudeDir { root, is_default: false }));
                signed = !v["accounts"].as_array().is_some_and(|l| l.iter().any(|a| a["place"] == at.as_str() && a["state"] == "login_needed"));
            }
            (ended, signed, auth.and_then(|a| a.email))
        }
        "openai" => {
            let exe = codex_account::find_codex().ok_or("Codex לא נמצא במחשב הזה")?;
            let ended = run(&SignIn { exe, args: vec!["login".into()], dir: None }, &data_dir)?;
            let v = codex_account::check(st);
            let who = store.sign_ins("openai", chrono::Utc::now()).map_err(err)?.unwrap_or_default().into_iter().next();
            (ended, v["state"] == "ok", who.and_then(|w| w.email))
        }
        // it asks for the account by itself when it is signed out; there is no separate sign-in command
        "google" => {
            let exe = crate::agy_usage::find_agy().ok_or("Antigravity CLI לא נמצא במחשב הזה. אפשר להתחבר בתוך תוכנת Antigravity")?;
            run(&SignIn { exe, args: vec![], dir: None }, &std::env::temp_dir())?;
            return Ok(json!({"state": "waiting"}));
        }
        _ => return Err("לחשבון הזה אין התחברות מתוך האפליקציה".into()),
    };
    let (ended, signed, now) = done;
    if signed {
        store.follow_account(provider, now.as_deref().or(email).unwrap_or("")).map_err(err)?;
    }
    let other = matches!((email, now.as_deref()), (Some(a), Some(b)) if !a.trim().eq_ignore_ascii_case(b));
    let state = if signed && other { "other_account" } else if signed { "ok" } else if ended { "not_signed_in" } else { "waiting" };
    store.audit("user", "connect_account", provider, state, None).map_err(err)?;
    Ok(json!({"state": state, "email": now}))
}

/// Stop following an account that was added here: Claude Code signs it out of its folder, then the folder is left.
/// Folders that he made himself are never touched.
#[tauri::command]
pub async fn remove_added_account(app: AppHandle, folder: String) -> CmdResult<()> {
    tauri::async_runtime::spawn_blocking(move || {
        let st = app.state::<AppState>();
        let store = st.live_store()?;
        let data_dir = st.inner.lock().map_err(err)?.data_dir.clone();
        let mut all = own_folders(&store, &data_dir);
        let i = all.iter().position(|d| d.to_string_lossy() == folder).ok_or("החשבון הזה לא נוסף מתוך האפליקציה")?;
        let exe = claude_usage::find_claude(None).ok_or("Claude Code לא נמצא במחשב הזה, ולכן אי אפשר לנתק את החשבון")?;
        claude_usage::run_capture_in(&exe, &["auth", "logout"], &data_dir, Duration::from_secs(30), Some(&all[i]))?;
        if claude_usage::auth_of(&exe, &data_dir, Some(&all[i])).is_none_or(|a| a.logged_in) {
            return Err("Claude Code לא אישר שהחשבון נותק, ולכן הוא נשאר ברשימה".into());
        }
        let d = all.remove(i);
        save_added(&store, &all)?;
        claude_dirs::set_added(all);
        store.forget_place(&place_of(&ClaudeDir { root: d, is_default: false })).map_err(err)?;
        store.audit("user", "remove_added_account", "anthropic", "ok", None).map_err(err)?;
        let _ = app.emit("accounts-changed", ());
        crate::claude_usage_run(&st, &app, false);
        let _ = app.emit("data-changed", ());
        Ok(())
    })
    .await
    .map_err(err)?
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_plain_email_becomes_an_argument() {
        assert_eq!(claude_args(Some(" a.b+c@x-y.co ")), ["auth", "login", "--claudeai", "--email", "a.b+c@x-y.co"]);
        for bad in ["a@x.co & calc", "--sso@x", "a\"@x.co", "a@b@c", "%PATH%@x.co", "", "שלום@x.co"] {
            assert_eq!(claude_args(Some(bad)).len(), 3, "{bad}");
        }
    }

    /// The sign-in runs in the folder of its account, and the usual folder is never the one set for the whole computer.
    #[cfg(unix)]
    #[test]
    fn a_sign_in_lands_in_its_own_folder() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("claude");
        std::fs::write(&exe, "#!/bin/sh\necho \"$* [$CLAUDE_CONFIG_DIR]\" >> out\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        let go = |dir: Option<PathBuf>| run(&SignIn { exe: exe.clone(), args: claude_args(Some("a@x.co")), dir }, d.path()).unwrap();
        assert!(go(None) && go(Some("/second".into())));
        let out = std::fs::read_to_string(d.path().join("out")).unwrap();
        assert_eq!(out, "auth login --claudeai --email a@x.co []\nauth login --claudeai --email a@x.co [/second]\n");
    }

    #[test]
    fn only_folders_made_here_are_followed() {
        let d = tempfile::tempdir().unwrap();
        let s = Store::open_in_memory().unwrap();
        let mine = next_folder(d.path()).unwrap();
        save_added(&s, &[mine.clone(), PathBuf::from("/etc"), d.path().join(FOLDER).join("..").join("x"), d.path().join(FOLDER).join("other")]).unwrap();
        assert_eq!(own_folders(&s, d.path()), [mine]);
    }
}
