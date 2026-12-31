//! Every Claude Code configuration folder on this computer, and the account each one signs in with.
//!
//! Claude Code keeps sessions, settings and its sign-in in `~/.claude` unless `CLAUDE_CONFIG_DIR`
//! points elsewhere. People with two Claude accounts run the second one from its own folder, often through VS Code:
//! `"claudeCode.environmentVariables": [{"name": "CLAUDE_CONFIG_DIR", "value": "D:\\Settings\\.claude-second"}]`,
//! so none of those sessions, tokens, quotas or hooks reached the app.
//!
//! Found from: the default folder, `CLAUDE_CONFIG_DIR` of this process, and that VS Code setting
//! (VS Code, VS Code Insiders, Cursor, Windsurf; default and named profiles), the same variable in the shell's start-up
//! files, folders named `.claude…` in the home folder that hold a sign-in, and folders the app made for an account the
//! owner added ([`set_added`]). Only the owner's own files are asked: the settings of a project that was opened in an
//! editor come from whoever wrote the project, and a folder found here is one that Claude Code is started with.
//! Read-only. A path on another computer is never followed.
//! The account comes from the folder's `.claude.json` → `oauthAccount` (`accountUuid`, `emailAddress`,
//! `organizationUuid` only). `.credentials.json` is never opened.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, RwLock};
use std::time::{Duration, Instant};

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ClaudeDir {
    pub root: PathBuf,
    /// `~/.claude` (its `.claude.json` sits in the home folder, not inside it).
    pub is_default: bool,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct DirAccount {
    pub account_id: Option<String>,
    pub email: Option<String>,
    pub organization_id: Option<String>,
}

fn home() -> Option<PathBuf> {
    std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).filter(|h| !h.is_empty()).map(PathBuf::from)
}

const MAX_SETTINGS: u64 = 1024 * 1024;
const MAX_STATE: u64 = 32 * 1024 * 1024;

/// An ordinary file of a sensible size; anything else is as if it was not there.
fn read_small(p: &Path, max: u64) -> Option<String> {
    use std::io::Read;
    if !std::fs::metadata(p).ok().is_some_and(|m| m.is_file() && m.len() <= max) {
        return None;
    }
    let mut s = String::new();
    std::fs::File::open(p).ok()?.take(max).read_to_string(&mut s).ok()?;
    Some(s)
}

/// `\\\\server\\share`, `\\\\?\\…`: touching one of these signs in to another computer.
fn on_another_computer(p: &Path) -> bool {
    let s = p.to_string_lossy();
    let mut c = s.chars();
    matches!((c.next(), c.next()), (Some('\\' | '/'), Some('\\' | '/')))
}

/// Same folder, spelled differently (case and slashes on Windows, a trailing separator).
fn key(p: &Path) -> String {
    let s = p.to_string_lossy().replace('\\', "/");
    let s = s.trim_end_matches('/').to_string();
    if cfg!(windows) {
        s.to_lowercase()
    } else {
        s
    }
}

/// `CLAUDE_CONFIG_DIR` values in an editor's `settings.json` (JSON with comments). Each entry of
/// `claudeCode.environmentVariables` is a flat `{"name": .., "value": ..}` object, so the object
/// around each `"CLAUDE_CONFIG_DIR"` is cut out and parsed alone.
pub fn config_dir_values(settings: &str) -> Vec<String> {
    let mut out = vec![];
    let mut from = 0;
    for _ in 0..50 {
        let Some(i) = settings[from..].find("\"CLAUDE_CONFIG_DIR\"").map(|i| i + from) else { break };
        from = i + 1;
        let (Some(open), Some(close)) = (settings[..i].rfind('{'), settings[i..].find('}').map(|c| c + i)) else { continue };
        let Ok(v) = serde_json::from_str::<serde_json::Value>(&settings[open..=close]) else { continue };
        if v.get("name").and_then(|n| n.as_str()) != Some("CLAUDE_CONFIG_DIR") {
            continue;
        }
        if let Some(val) = v.get("value").and_then(|x| x.as_str()).map(str::trim).filter(|x| !x.is_empty() && x.len() < 500) {
            out.push(val.to_string());
        }
    }
    out
}

fn editor_user_folders() -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
    };
    let Some(base) = base else { return vec![] };
    ["Code", "Code - Insiders", "Cursor", "Windsurf"].iter().map(|app| base.join(app).join("User")).collect()
}

/// Editor settings files that can carry the Claude Code extension's environment.
fn editor_settings_files() -> Vec<PathBuf> {
    let mut out = vec![];
    for user in editor_user_folders() {
        out.push(user.join("settings.json"));
        if let Ok(rd) = std::fs::read_dir(user.join("profiles")) {
            out.extend(rd.flatten().map(|e| e.path().join("settings.json")));
        }
    }
    out
}

static ADDED: RwLock<Vec<PathBuf>> = RwLock::new(Vec::new());
type Found = Option<(Instant, Vec<PathBuf>)>;
static FOUND: Mutex<Found> = Mutex::new(None);
/// The other places are looked through once in a while, not on every pass.
const LOOK_EVERY: Duration = Duration::from_secs(300);

/// `~/.claude`, whether or not it exists yet.
pub fn usual_dir() -> Option<ClaudeDir> {
    Some(ClaudeDir { root: home()?.join(".claude"), is_default: true })
}

/// Folders of accounts the owner added in the app.
pub fn set_added(dirs: Vec<PathBuf>) {
    *ADDED.write().unwrap_or_else(|e| e.into_inner()) = dirs;
}

/// All Claude Code folders that exist, default first, each once.
pub fn config_dirs() -> Vec<ClaudeDir> {
    let mut cands: Vec<(PathBuf, bool)> = vec![];
    if let Some(h) = home() {
        cands.push((h.join(".claude"), true));
    }
    cands.extend(ADDED.read().unwrap_or_else(|e| e.into_inner()).iter().map(|d| (d.clone(), false)));
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        cands.push((PathBuf::from(d), false));
    }
    for f in editor_settings_files() {
        if let Some(s) = read_small(&f, MAX_SETTINGS) {
            cands.extend(config_dir_values(&s).into_iter().map(|v| (PathBuf::from(v), false)));
        }
    }
    let known = FOUND.lock().unwrap_or_else(|e| e.into_inner()).as_ref().filter(|(at, _)| at.elapsed() <= LOOK_EVERY).map(|(_, v)| v.clone());
    let further = known.unwrap_or_else(|| {
        let v = look_further(); // files are read without the lock
        *FOUND.lock().unwrap_or_else(|e| e.into_inner()) = Some((Instant::now(), v.clone()));
        v
    });
    cands.extend(further.into_iter().map(|d| (d, false)));
    dedupe(cands)
}

fn look_further() -> Vec<PathBuf> {
    let mut out = vec![];
    if let Some(h) = home() {
        for f in shell_files(&h) {
            if let Some(s) = read_small(&f, MAX_SETTINGS) {
                out.extend(shell_values(&s, &h));
            }
        }
        out.extend(home_folders(&h));
    }
    out
}

/// `~/.claude-work` and the like: only a folder that Claude Code itself signed in from (its own `.claude.json` there
/// names an account). A backup copy of `~/.claude` has none, because the default sign-in sits outside that folder.
fn home_folders(home: &Path) -> Vec<PathBuf> {
    let Ok(rd) = std::fs::read_dir(home) else { return vec![] };
    let mut v: Vec<PathBuf> = rd
        .flatten()
        .filter(|e| e.file_name().to_string_lossy().starts_with(".claude") && e.file_name() != ".claude")
        .map(|e| e.path())
        .filter(|p| p.is_dir() && read_small(&p.join(".claude.json"), MAX_STATE).is_some_and(|s| account_from_state(&s).is_some()))
        .collect();
    v.sort();
    v
}

fn shell_files(home: &Path) -> Vec<PathBuf> {
    let mut v: Vec<PathBuf> = [".bashrc", ".bash_profile", ".profile", ".zshrc", ".zprofile"].iter().map(|f| home.join(f)).collect();
    for docs in [home.join("Documents"), home.join("OneDrive").join("Documents")] {
        for shell in ["PowerShell", "WindowsPowerShell"] {
            v.push(docs.join(shell).join("Microsoft.PowerShell_profile.ps1"));
            v.push(docs.join(shell).join("profile.ps1"));
        }
    }
    v
}

/// Folders given to `CLAUDE_CONFIG_DIR` in a shell start-up file. Only that one value is taken, and only a plain path
/// (the home folder may be written as `~`, `$HOME`, `$env:USERPROFILE` or `%USERPROFILE%`).
fn shell_values(text: &str, home: &Path) -> Vec<PathBuf> {
    let mut out = vec![];
    for line in text.lines().map(str::trim).filter(|l| !l.starts_with('#')) {
        let mut rest = line;
        while let Some(i) = rest.find("CLAUDE_CONFIG_DIR") {
            rest = &rest[i + "CLAUDE_CONFIG_DIR".len()..];
            let Some(v) = rest.trim_start().strip_prefix('=') else { continue };
            let v = v.trim_start();
            let raw = match v.chars().next() {
                Some(q @ ('"' | '\'')) => v[1..].split(q).next(),
                _ => v.split(|c: char| c.is_whitespace() || matches!(c, ';' | '&' | '"' | '\'')).next(),
            };
            let Some(raw) = raw.filter(|r| !r.is_empty() && r.len() < 500) else { continue };
            let from_home = ["$env:USERPROFILE", "%USERPROFILE%", "${HOME}", "$HOME", "~"].iter().find_map(|p| raw.strip_prefix(p));
            let path = match from_home {
                Some(r) => home.join(r.trim_start_matches(['/', '\\'])),
                None => PathBuf::from(raw),
            };
            if !path.to_string_lossy().contains(['$', '%', '`']) {
                out.push(path);
            }
        }
    }
    out
}

fn dedupe(cands: Vec<(PathBuf, bool)>) -> Vec<ClaudeDir> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for (root, is_default) in cands {
        if !root.is_absolute() || (!is_default && on_another_computer(&root)) || !root.is_dir() || !seen.insert(key(&root)) {
            continue;
        }
        out.push(ClaudeDir { root, is_default });
    }
    out
}

impl ClaudeDir {
    pub fn projects(&self) -> PathBuf {
        self.root.join("projects")
    }

    pub fn settings_file(&self) -> PathBuf {
        self.root.join("settings.json")
    }

    /// `.claude.json`: inside the folder when `CLAUDE_CONFIG_DIR` is used, in the home folder otherwise.
    fn state_files(&self) -> Vec<PathBuf> {
        let mut v = vec![self.root.join(".claude.json")];
        if self.is_default {
            if let Some(h) = home() {
                v.push(h.join(".claude.json"));
            }
        }
        v
    }

    /// The account this folder is signed in with (from Claude Code's own state file).
    pub fn account(&self) -> DirAccount {
        self.state_files().iter().find_map(|f| read_small(f, MAX_STATE).and_then(|s| account_from_state(&s))).unwrap_or_default()
    }
}

/// `oauthAccount` ids and e-mail from `.claude.json`; nothing else is kept.
pub fn account_from_state(s: &str) -> Option<DirAccount> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let a = v.get("oauthAccount")?;
    let id = |k: &str| a.get(k).and_then(|x| x.as_str()).filter(|x| (8..=100).contains(&x.len()) && x.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).map(str::to_string);
    let email = a.get("emailAddress").and_then(|x| x.as_str()).filter(|e| e.contains('@') && e.len() <= 320).map(str::to_string);
    let acc = DirAccount { account_id: id("accountUuid"), email, organization_id: id("organizationUuid") };
    acc.account_id.is_some().then_some(acc)
}

/// The account of a Claude desktop app session, from its working folder:
/// `…\Claude-Data\…\scratch-workspaces\<account uuid>\<organization uuid>\scratch-…` (seen on the client's PC).
pub fn account_from_workspace_cwd(cwd: &str) -> Option<String> {
    let parts: Vec<&str> = cwd.split(['\\', '/']).collect();
    let i = parts.iter().position(|p| p.eq_ignore_ascii_case("scratch-workspaces"))?;
    let is_uuid = |s: &str| s.len() == 36 && s.chars().all(|c| c.is_ascii_hexdigit() || c == '-') && s.matches('-').count() == 4;
    let acc = parts.get(i + 1).filter(|s| is_uuid(s))?;
    parts.get(i + 2).filter(|s| is_uuid(s))?;
    Some(acc.to_lowercase())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn finds_the_folder_in_vscode_settings_with_comments() {
        let s = r#"{
            // Claude
            "claudeCode.preferredLocation": "panel",
            "claudeCode.environmentVariables": [
                { "name": "CLAUDE_CONFIG_DIR", "value": "D:\\Settings\\.claude-second" },
                { "value": "x", "name": "OTHER" },
            ],
            "terminal.integrated.env.windows": { "CLAUDE_CONFIG_DIR_NOTE": "no" }
        }"#;
        assert_eq!(config_dir_values(s), vec!["D:\\Settings\\.claude-second".to_string()]);
        assert!(config_dir_values(r#"{"a": "CLAUDE_CONFIG_DIR"}"#).is_empty());
    }

    #[test]
    fn a_second_account_is_found_where_people_set_it() {
        let d = tempfile::tempdir().unwrap();
        let h = d.path();
        let signed = r#"{"oauthAccount":{"accountUuid":"aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa","emailAddress":"b@b.co"}}"#;
        for (dir, state) in [(".claude", Some(signed)), (".claude-work", Some(signed)), (".claude-backup", None)] {
            std::fs::create_dir_all(h.join(dir).join("projects")).unwrap();
            if let Some(s) = state {
                std::fs::write(h.join(dir).join(".claude.json"), s).unwrap();
            }
        }
        assert_eq!(home_folders(h), vec![h.join(".claude-work")]);
        let text = "# export CLAUDE_CONFIG_DIR=/old\nalias work='CLAUDE_CONFIG_DIR=~/.claude-work claude'\nexport CLAUDE_CONFIG_DIR=\"$HOME/two words\"\nfunction w { $env:CLAUDE_CONFIG_DIR = \"D:\\cc\\b\"; claude }\nCLAUDE_CONFIG_DIR=$OTHER/x\necho $CLAUDE_CONFIG_DIR";
        assert_eq!(shell_values(text, h), vec![h.join(".claude-work"), h.join("two words"), PathBuf::from("D:\\cc\\b")]);
    }

    #[test]
    fn only_ordinary_files_and_folders_of_this_computer() {
        let d = tempfile::tempdir().unwrap();
        let f = d.path().join("s.json");
        std::fs::write(&f, "x".repeat(100)).unwrap();
        assert_eq!(read_small(&f, 100).map(|s| s.len()), Some(100));
        assert!(read_small(&f, 99).is_none() && read_small(d.path(), 99).is_none());
        for p in [r"\\server\share\x", "//server/share", r"\\?\C:\x", r"\/server/x"] {
            assert!(on_another_computer(Path::new(p)), "{p}");
        }
        assert!(!on_another_computer(Path::new(r"C:\Users\x")) && !on_another_computer(Path::new("/home/x")));
        let many = r#"{"name":"CLAUDE_CONFIG_DIR","value":"/a"},"#.repeat(500);
        assert_eq!(config_dir_values(&many).len(), 50);
    }

    #[test]
    fn account_only_ids_and_email() {
        let s = r#"{"oauthAccount":{"accountUuid":"bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb","emailAddress":"a@b.com","organizationUuid":"cccccccc-3333-4333-8333-cccccccccccc","fullName":"X"},"userID":"zzz"}"#;
        let a = account_from_state(s).unwrap();
        assert_eq!(a.account_id.as_deref(), Some("bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb"));
        assert_eq!(a.email.as_deref(), Some("a@b.com"));
        assert_eq!(a.organization_id.as_deref(), Some("cccccccc-3333-4333-8333-cccccccccccc"));
        assert!(account_from_state(r#"{"oauthAccount":{"emailAddress":"a@b.com"}}"#).is_none());
        assert!(account_from_state("{}").is_none());
    }

    #[test]
    fn desktop_workspace_folder_names_the_account() {
        let c = r"C:\Users\Admin\AppData\Local\Claude-Data\claude_x\scratch-workspaces\bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb\cccccccc-3333-4333-8333-cccccccccccc\scratch-2026-10-20-abc123";
        assert_eq!(account_from_workspace_cwd(c).as_deref(), Some("bbbbbbbb-2222-4222-8222-bbbbbbbbbbbb"));
        assert_eq!(account_from_workspace_cwd(r"D:\Dashboards\workspace"), None);
        assert_eq!(account_from_workspace_cwd(r"C:\x\scratch-workspaces\notauuid\y"), None);
    }

    #[test]
    fn each_folder_once_and_only_existing_ones() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a");
        std::fs::create_dir_all(&a).unwrap();
        let spelled = PathBuf::from(format!("{}/", a.to_string_lossy()));
        let got = dedupe(vec![(a.clone(), true), (spelled, false), (d.path().join("missing"), false), (PathBuf::from("rel"), false)]);
        assert_eq!(got, vec![ClaudeDir { root: a.clone(), is_default: true }]);
        let st = ClaudeDir { root: a.clone(), is_default: false };
        std::fs::write(a.join(".claude.json"), r#"{"oauthAccount":{"accountUuid":"aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa"}}"#).unwrap();
        assert_eq!(st.account().account_id.as_deref(), Some("aaaaaaaa-1111-4111-8111-aaaaaaaaaaaa"));
        assert_eq!(st.projects(), a.join("projects"));
    }
}
