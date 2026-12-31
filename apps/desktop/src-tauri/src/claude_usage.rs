//! Claude plan usage per model, through Claude Code's own `/usage` command:
//! `claude -p /usage --output-format stream-json --verbose --no-session-persistence`.
//! Verified on Claude Code 2.1.345 (Max plan, Windows, 2026-12-13): no model call, zero cost,
//! about 12 s. Anthropic marks the report shape as experimental.
//!
//! Safety rules (a real mistake cost tokens once, when a shell rewrote `/usage` into a path and
//! the text reached a model):
//! * the program is started directly with an argument array, never through a shell;
//! * a result is accepted only when it carries `usage_report`;
//! * if the run shows any model turn or cost, automatic checks stop until the user retries by hand.
//!
//! No credentials are read; `claude auth status` output is parsed for `loggedIn`, `email` and
//! `subscriptionType` (the plan's name, to tell which offers concern this account) only
//! and never logged.

use geeknet_core::plan::{parse_usage_run, UsageRun, WindowReport};
use serde_json::Value;
use std::io::Read;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

pub const SETTING_POLL: &str = "claude_usage_poll";
pub const SETTING_BLOCKED: &str = "claude_usage_blocked";
pub const SOURCE: &str = "claude_usage_command";

/// File with `{"disableAllHooks":true}` passed to `--settings`, so a check never runs the user's
/// hooks (a file works for `claude.exe` and for an npm `claude.cmd` alike; inline JSON does not
/// survive batch-file quoting).
pub fn write_settings_file(dir: &Path) -> std::io::Result<PathBuf> {
    let p = dir.join("claude-usage-settings.json");
    let want = r#"{"disableAllHooks":true}"#;
    if std::fs::read_to_string(&p).ok().as_deref() != Some(want) {
        std::fs::write(&p, want)?;
    }
    Ok(p)
}

/// The exact arguments (tested on Claude Code 2.1.345: report returned, zero cost, zero turns).
/// `/usage` must stay a single untouched argument. `--strict-mcp-config` with no config keeps the
/// user's MCP servers from starting on every check.
pub fn usage_args(settings_file: &Path) -> Vec<String> {
    let mut a: Vec<String> = ["-p", "/usage", "--output-format", "stream-json", "--verbose", "--no-session-persistence", "--settings"].iter().map(|s| s.to_string()).collect();
    a.push(settings_file.to_string_lossy().into_owned());
    a.push("--strict-mcp-config".into());
    a
}

fn newest(paths: Vec<PathBuf>) -> Option<PathBuf> {
    paths.into_iter().filter_map(|p| Some((std::fs::metadata(&p).ok()?.modified().ok()?, p))).max_by_key(|(t, _)| *t).map(|(_, p)| p)
}

fn children(dir: &Path) -> Vec<PathBuf> {
    std::fs::read_dir(dir).map(|rd| rd.flatten().map(|e| e.path()).filter(|p| p.is_dir()).collect()).unwrap_or_default()
}

/// Where is Claude Code? A path the user set, then PATH, then the usual install folders
/// (native installer; the copy that ships inside the Claude desktop app).
pub fn find_claude(configured: Option<&str>) -> Option<PathBuf> {
    if let Some(p) = configured.map(PathBuf::from).filter(|p| p.is_file()) {
        return Some(p);
    }
    let names: &[&str] = if cfg!(windows) { &["claude.exe", "claude.cmd"] } else { &["claude"] };
    if let Some(path) = std::env::var_os("PATH") {
        for dir in std::env::split_paths(&path) {
            for n in names {
                let p = dir.join(n);
                if p.is_file() {
                    return Some(p);
                }
            }
        }
    }
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(PathBuf::from)?;
    for n in names {
        let p = home.join(".local").join("bin").join(n);
        if p.is_file() {
            return Some(p);
        }
    }
    // Claude desktop app: %LOCALAPPDATA%\Claude-Data\<profile>\claude-code\<version>\<build>\claude.exe
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA")?).join("Claude-Data");
    let mut found = vec![];
    for profile in children(&base) {
        for version in children(&profile.join("claude-code")) {
            for build in children(&version) {
                let p = build.join("claude.exe");
                if p.is_file() {
                    found.push(p);
                }
            }
        }
    }
    newest(found)
}

/// Run a program directly (no shell), capture stdout, kill it after `timeout`.
pub fn run_capture<S: AsRef<std::ffi::OsStr>>(exe: &Path, args: &[S], cwd: &Path, timeout: Duration) -> Result<String, String> {
    run_capture_in(exe, args, cwd, timeout, None)
}

/// [`run_capture`] with `CLAUDE_CONFIG_DIR` set: Claude Code then uses that folder's sign-in. Without a folder the
/// variable is taken out of the child's environment: on a computer that sets it for everyone, the usual folder would
/// otherwise never be asked, and the other one would be asked twice.
pub fn run_capture_in<S: AsRef<std::ffi::OsStr>>(exe: &Path, args: &[S], cwd: &Path, timeout: Duration, config_dir: Option<&Path>) -> Result<String, String> {
    let mut c = Command::new(exe);
    match config_dir {
        Some(d) => c.env("CLAUDE_CONFIG_DIR", d),
        None => c.env_remove("CLAUDE_CONFIG_DIR"),
    };
    c.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    // "Text file busy" (ETXTBSY, Linux): a program file that was just written can stay open for a moment in a
    // child that another thread forked at that instant. It is transient, so retry briefly.
    let mut tries = 0;
    let mut child = loop {
        match c.spawn() {
            Err(e) if e.raw_os_error() == Some(26) && cfg!(unix) && tries < 20 => {
                tries += 1;
                std::thread::sleep(Duration::from_millis(25));
            }
            r => break r.map_err(|e| e.to_string())?,
        }
    };
    let mut out = child.stdout.take().ok_or("no stdout")?;
    let reader = std::thread::spawn(move || {
        let mut s = Vec::new();
        let _ = (&mut out).take(4 * 1024 * 1024).read_to_end(&mut s);
        String::from_utf8_lossy(&s).into_owned()
    });
    let start = Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(_)) => break,
            Ok(None) if start.elapsed() >= timeout => {
                let _ = child.kill(); // our own child, by handle
                let _ = child.wait();
                return Err("timeout".into());
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(150)),
            Err(e) => return Err(e.to_string()),
        }
    }
    reader.join().map_err(|_| "reader failed".to_string())
}

#[derive(Debug, PartialEq)]
pub enum Outcome {
    Report { windows: Vec<WindowReport>, email: Option<String> },
    LoginNeeded,
    NotFound,
    Charged,
    NoReport,
    Failed(String),
}

/// Who Claude Code is signed in as, by its own `auth status`.
#[derive(Debug, Clone, Default, PartialEq)]
pub struct Auth {
    pub logged_in: bool,
    pub email: Option<String>,
    pub plan: Option<String>,
    /// This check also read the account's limits, so `plan` tells Max and Ultra apart.
    pub limits_read: bool,
}

/// `auth status` calls Ultra (the former Max 20x) "max" too. The limits tell them apart: Max has a five-hour limit,
/// a verified Ultra account has none (support.claude.com 11049741 and 17728952, read 2026-12-31). An Ultra account
/// that Anthropic has not verified yet still has one, and stays "max" here until then.
fn plan_by_limits(plan: Option<String>, windows: &[geeknet_core::plan::WindowReport]) -> Option<String> {
    let has = |w: &str| windows.iter().any(|x| x.window == w);
    if plan.as_deref() == Some("max") && has("seven_day") && !has("five_hour") { Some("ultra".into()) } else { plan }
}

/// `claude auth status` → signed in?, e-mail, plan name. Nothing else is kept.
pub fn parse_auth_status(stdout: &str) -> Option<Auth> {
    let start = stdout.find('{')?;
    let v: Value = serde_json::from_str(stdout[start..].trim()).ok()?;
    let logged_in = v.get("loggedIn")?.as_bool()?;
    let email = v.get("email").and_then(|e| e.as_str()).filter(|e| e.contains('@')).map(|e| e.chars().take(320).collect());
    let plan = v.get("subscriptionType").and_then(|p| p.as_str()).filter(|p| !p.is_empty() && p.len() <= 40 && p.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')).map(str::to_string);
    Some(Auth { logged_in, email, plan, limits_read: false })
}

/// Who a folder is signed in as. `None` = no answer.
pub fn auth_of(exe: &Path, cwd: &Path, config_dir: Option<&Path>) -> Option<Auth> {
    run_capture_in(exe, &["auth", "status"], cwd, Duration::from_secs(30), config_dir).ok().and_then(|s| parse_auth_status(&s))
}

// only the Unix end-to-end test calls it
#[cfg(all(test, unix))]
pub fn check(configured_exe: Option<&str>, cwd: &Path) -> Outcome {
    check_in(configured_exe, cwd, None)
}

#[cfg(all(test, unix))]
pub fn check_in(configured_exe: Option<&str>, cwd: &Path, config_dir: Option<&Path>) -> Outcome {
    check_who(configured_exe, cwd, config_dir).1
}

/// One check for the account of a Claude Code folder (`None` = Claude Code's usual one).
/// Also says who is signed in (`None` = Claude Code did not answer that).
pub fn check_who(configured_exe: Option<&str>, cwd: &Path, config_dir: Option<&Path>) -> (Option<Auth>, Outcome) {
    let Some(exe) = find_claude(configured_exe) else { return (None, Outcome::NotFound) };
    let mut auth = auth_of(&exe, cwd, config_dir);
    if auth.as_ref().is_some_and(|a| !a.logged_in) {
        return (auth, Outcome::LoginNeeded);
    }
    let settings = match write_settings_file(cwd) {
        Ok(p) => p,
        Err(e) => return (auth, Outcome::Failed(e.to_string())),
    };
    let out = match run_capture_in(&exe, &usage_args(&settings), cwd, Duration::from_secs(90), config_dir) {
        Ok(o) => o,
        Err(e) => return (auth, Outcome::Failed(e)),
    };
    let email = auth.as_ref().and_then(|a| a.email.clone());
    let outcome = match parse_usage_run(&out) {
        UsageRun::Report(windows) => {
            if let Some(a) = auth.as_mut() {
                a.plan = plan_by_limits(a.plan.take(), &windows);
                a.limits_read = true;
            }
            Outcome::Report { windows, email }
        }
        UsageRun::NotLoggedIn => Outcome::LoginNeeded,
        UsageRun::Charged => Outcome::Charged,
        UsageRun::NoReport => Outcome::NoReport,
    };
    (auth, outcome)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ultra_is_max_without_a_five_hour_limit() {
        let run = |kinds: &[&str]| {
            let limits: Vec<String> = kinds.iter().map(|k| format!(r#"{{"kind":"{k}","percent":0}}"#)).collect();
            let line = format!(r#"{{"type":"assistant","usage_report":{{"rate_limits":{{"limits":[{}]}}}}}}"#, limits.join(","));
            match parse_usage_run(&line) {
                UsageRun::Report(w) => w,
                _ => vec![],
            }
        };
        let plan = |p: &str, kinds: &[&str]| plan_by_limits(Some(p.into()), &run(kinds)).unwrap();
        assert_eq!(plan("max", &["weekly_all"]), "ultra");
        assert_eq!(plan("max", &["session", "weekly_all"]), "max", "an idle five-hour limit is still reported, at 0");
        assert_eq!(plan("max", &["weekly_scoped"]), "max", "an incomplete answer proves nothing");
        assert_eq!(plan("max", &[]), "max");
        assert_eq!(plan("team", &["weekly_all"]), "team");
        assert_eq!(plan_by_limits(None, &run(&["weekly_all"])), None);
    }

    #[test]
    fn usage_is_one_plain_argument() {
        let d = tempfile::tempdir().unwrap();
        let f = write_settings_file(d.path()).unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), r#"{"disableAllHooks":true}"#);
        let a = usage_args(&f);
        assert_eq!(&a[..2], &["-p", "/usage"]);
        let i = a.iter().position(|x| x == "--settings").unwrap();
        assert_eq!(a[i + 1], f.to_string_lossy());
        assert_eq!(a.last().map(String::as_str), Some("--strict-mcp-config"));
    }

    #[test]
    fn auth_status_keeps_only_login_email_and_plan() {
        let s = r#"{"loggedIn":true,"authMethod":"claude.ai","email":"owner@example.com","orgId":"org-1","orgName":"X","subscriptionType":"max"}"#;
        assert_eq!(parse_auth_status(s), Some(Auth { logged_in: true, email: Some("owner@example.com".into()), plan: Some("max".into()), limits_read: false }));
        assert_eq!(parse_auth_status(r#"{"loggedIn":false,"authMethod":"none"}"#), Some(Auth::default()));
        assert_eq!(parse_auth_status("not json"), None);
    }

    /// Two accounts, and `CLAUDE_CONFIG_DIR` set for the whole computer: the usual folder is asked as itself.
    #[cfg(unix)]
    #[test]
    fn the_usual_folder_is_not_answered_by_the_other_account() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("claude");
        std::fs::write(&exe, "#!/bin/sh\nprintf '{\"loggedIn\":true,\"email\":\"%s@example.com\"}' \"$(basename \"${CLAUDE_CONFIG_DIR:-usual}\")\"\n").unwrap();
        std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        // a folder that does not exist, so no other test here follows it
        std::env::set_var("CLAUDE_CONFIG_DIR", "/nonexistent-geeknet-test/second");
        let ask = |dir: Option<&Path>| auth_of(&exe, d.path(), dir).and_then(|a| a.email);
        let got = (ask(None), ask(Some(Path::new("/nonexistent-geeknet-test/second"))));
        std::env::remove_var("CLAUDE_CONFIG_DIR");
        assert_eq!(got, (Some("usual@example.com".into()), Some("second@example.com".into())));
    }

    #[cfg(unix)]
    #[test]
    fn runs_directly_and_times_out() {
        let d = std::env::temp_dir();
        assert_eq!(run_capture(Path::new("/bin/echo"), &["/usage"], &d, Duration::from_secs(5)).unwrap().trim(), "/usage");
        assert_eq!(run_capture(Path::new("/bin/sleep"), &["5"], &d, Duration::from_millis(300)), Err("timeout".into()));
    }

    #[cfg(unix)]
    #[test]
    fn end_to_end_with_a_fake_claude() {
        use std::os::unix::fs::PermissionsExt;
        let d = tempfile::tempdir().unwrap();
        let exe = d.path().join("claude");
        let script = |body: &str| {
            std::fs::write(&exe, format!("#!/bin/sh\n{body}\n")).unwrap();
            std::fs::set_permissions(&exe, std::fs::Permissions::from_mode(0o755)).unwrap();
        };
        let ok = r#"{"type":"assistant","usage_report":{"rate_limits":{"limits":[{"kind":"weekly_scoped","percent":2,"resets_at":"2026-12-19T09:59:59.6+00:00","scope":{"model":{"display_name":"Fable"}}}]}}}
{"type":"result","is_error":false,"total_cost_usd":0,"num_turns":0}"#;
        script(&format!("if [ \"$1\" = auth ]; then echo '{{\"loggedIn\":true,\"email\":\"a@b.co\"}}'; exit 0; fi\n[ \"$2\" = /usage ] || exit 3\ngrep -q disableAllHooks \"$8\" || exit 4\n[ \"$9\" = --strict-mcp-config ] || exit 5\ncat <<'X'\n{ok}\nX"));
        let p = exe.to_string_lossy().into_owned();
        match check(Some(&p), d.path()) {
            Outcome::Report { windows, email } => {
                assert_eq!(windows[0].window, "seven_day:Fable");
                assert_eq!(email.as_deref(), Some("a@b.co"));
            }
            o => panic!("{o:?}"),
        }
        script("if [ \"$1\" = auth ]; then echo '{\"loggedIn\":false}'; exit 0; fi\necho should-not-run; exit 1");
        assert_eq!(check(Some(&p), d.path()), Outcome::LoginNeeded);
        script("if [ \"$1\" = auth ]; then echo '{\"loggedIn\":true}'; exit 0; fi\necho '{\"type\":\"result\",\"total_cost_usd\":0.058,\"num_turns\":1}'");
        assert_eq!(check(Some(&p), d.path()), Outcome::Charged);
        // a second account's folder: Claude Code gets it as CLAUDE_CONFIG_DIR, and only then answers with that e-mail
        script(&format!("if [ \"$1\" = auth ]; then [ \"$CLAUDE_CONFIG_DIR\" = /second ] && echo '{{\"loggedIn\":true,\"email\":\"two@b.co\"}}' || echo '{{\"loggedIn\":false}}'; exit 0; fi\ncat <<'X'\n{ok}\nX"));
        assert_eq!(check(Some(&p), d.path()), Outcome::LoginNeeded);
        match check_in(Some(&p), d.path(), Some(Path::new("/second"))) {
            Outcome::Report { email, .. } => assert_eq!(email.as_deref(), Some("two@b.co")),
            o => panic!("{o:?}"),
        }
    }
}
