//! Every Claude Code configuration folder on this computer, and the account each one signs in with.
//!
//! Claude Code keeps sessions, settings and its sign-in in `~/.claude` unless `CLAUDE_CONFIG_DIR`
//! points elsewhere. People with two Claude accounts run the second one from its own folder: on the
//! client's PC (2026-12-21) VS Code starts Claude Code with
//! `"claudeCode.environmentVariables": [{"name": "CLAUDE_CONFIG_DIR", "value": "D:\\AgentSettings\\.claude-toby"}]`
//! (account oritu75), so none of those sessions, tokens, quotas or hooks reached the app.
//!
//! Found from: the default folder, `CLAUDE_CONFIG_DIR` of this process, and that VS Code setting
//! (VS Code, VS Code Insiders, Cursor, Windsurf; default and named profiles). Read-only.
//! The account comes from the folder's `.claude.json` → `oauthAccount` (`accountUuid`, `emailAddress`,
//! `organizationUuid` only). `.credentials.json` is never opened.

use std::path::{Path, PathBuf};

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
    while let Some(i) = settings[from..].find("\"CLAUDE_CONFIG_DIR\"").map(|i| i + from) {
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

/// Editor settings files that can carry the Claude Code extension's environment.
fn editor_settings_files() -> Vec<PathBuf> {
    let base = if cfg!(windows) {
        std::env::var_os("APPDATA").map(PathBuf::from)
    } else if cfg!(target_os = "macos") {
        home().map(|h| h.join("Library").join("Application Support"))
    } else {
        std::env::var_os("XDG_CONFIG_HOME").map(PathBuf::from).or_else(|| home().map(|h| h.join(".config")))
    };
    let Some(base) = base else { return vec![] };
    let mut out = vec![];
    for app in ["Code", "Code - Insiders", "Cursor", "Windsurf"] {
        let user = base.join(app).join("User");
        out.push(user.join("settings.json"));
        if let Ok(rd) = std::fs::read_dir(user.join("profiles")) {
            out.extend(rd.flatten().map(|e| e.path().join("settings.json")));
        }
    }
    out
}

/// All Claude Code folders that exist, default first, each once.
pub fn config_dirs() -> Vec<ClaudeDir> {
    let mut cands: Vec<(PathBuf, bool)> = vec![];
    if let Some(h) = home() {
        cands.push((h.join(".claude"), true));
    }
    if let Some(d) = std::env::var_os("CLAUDE_CONFIG_DIR").filter(|d| !d.is_empty()) {
        cands.push((PathBuf::from(d), false));
    }
    for f in editor_settings_files() {
        if let Ok(s) = std::fs::read_to_string(&f) {
            cands.extend(config_dir_values(&s).into_iter().map(|v| (PathBuf::from(v), false)));
        }
    }
    dedupe(cands)
}

fn dedupe(cands: Vec<(PathBuf, bool)>) -> Vec<ClaudeDir> {
    let mut seen = std::collections::HashSet::new();
    let mut out = vec![];
    for (root, is_default) in cands {
        if !root.is_absolute() || !root.is_dir() || !seen.insert(key(&root)) {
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
        self.state_files().iter().find_map(|f| std::fs::read_to_string(f).ok().and_then(|s| account_from_state(&s))).unwrap_or_default()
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
                { "name": "CLAUDE_CONFIG_DIR", "value": "D:\\AgentSettings\\.claude-toby" },
                { "value": "x", "name": "OTHER" },
            ],
            "terminal.integrated.env.windows": { "CLAUDE_CONFIG_DIR_NOTE": "no" }
        }"#;
        assert_eq!(config_dir_values(s), vec!["D:\\AgentSettings\\.claude-toby".to_string()]);
        assert!(config_dir_values(r#"{"a": "CLAUDE_CONFIG_DIR"}"#).is_empty());
    }

    #[test]
    fn account_only_ids_and_email() {
        let s = r#"{"oauthAccount":{"accountUuid":"5f6509b8-5b53-4573-889a-92c95d67d303","emailAddress":"a@b.com","organizationUuid":"0851120b-71ed-4094-bcd9-b5f80702b147","fullName":"X"},"userID":"zzz"}"#;
        let a = account_from_state(s).unwrap();
        assert_eq!(a.account_id.as_deref(), Some("5f6509b8-5b53-4573-889a-92c95d67d303"));
        assert_eq!(a.email.as_deref(), Some("a@b.com"));
        assert_eq!(a.organization_id.as_deref(), Some("0851120b-71ed-4094-bcd9-b5f80702b147"));
        assert!(account_from_state(r#"{"oauthAccount":{"emailAddress":"a@b.com"}}"#).is_none());
        assert!(account_from_state("{}").is_none());
    }

    #[test]
    fn desktop_workspace_folder_names_the_account() {
        let c = r"C:\Users\Admin\AppData\Local\Claude-Data\claude_pzs8\scratch-workspaces\5f6509b8-5b53-4573-889a-92c95d67d303\0851120b-71ed-4094-bcd9-b5f80702b147\scratch-2026-10-20-b8bd97";
        assert_eq!(account_from_workspace_cwd(c).as_deref(), Some("5f6509b8-5b53-4573-889a-92c95d67d303"));
        assert_eq!(account_from_workspace_cwd(r"D:\Dashboards\ori-workspace"), None);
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
        std::fs::write(a.join(".claude.json"), r#"{"oauthAccount":{"accountUuid":"ee1eaf81-fb17-4c53-9f76-c23202568e4b"}}"#).unwrap();
        assert_eq!(st.account().account_id.as_deref(), Some("ee1eaf81-fb17-4c53-9f76-c23202568e4b"));
        assert_eq!(st.projects(), a.join("projects"));
    }
}
