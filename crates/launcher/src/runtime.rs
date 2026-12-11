//! Managed runs inside Docker containers and WSL distributions.
//!
//! Rule: stop ONLY what we started. Never `docker stop $(docker ps -q)`, never `wsl --shutdown`
//! or `wsl --terminate`, never kill by process name.
//!
//! * Docker: the container is started with a unique name and the label `geeknet.managed=<run_id>`.
//!   Stop = `docker stop` of the container ids that carry exactly that label.
//! * WSL: the command runs in its own session/process group inside the distro (`setsid`), its pgid is
//!   written to a per-run file, and stop = `kill -TERM -- -<pgid>` then `-KILL` after a grace period.

use std::process::{Command, Stdio};
use std::time::Duration;

pub const DOCKER_LABEL: &str = "geeknet.managed";

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Runtime {
    Host,
    Docker { image: String },
    Wsl { distro: Option<String> },
}

/// Run ids are UUIDs; keep only safe characters anyway, since they end up in names and shell text.
pub fn safe_id(run_id: &str) -> String {
    run_id.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').take(64).collect()
}

pub fn container_name(run_id: &str) -> String {
    format!("geeknet-{}", safe_id(run_id))
}

fn valid_image(image: &str) -> bool {
    !image.is_empty() && !image.starts_with('-') && image.chars().all(|c| c.is_ascii_alphanumeric() || "._-/:@".contains(c))
}

/// `docker run` arguments for a managed container. Env vars are passed by name only (`-e NAME`),
/// so their values (tokens) never appear on the command line; set them on the docker CLI process.
pub fn docker_run_args(run_id: &str, image: &str, env_names: &[&str], cmd: &[String]) -> Result<Vec<String>, String> {
    if !valid_image(image) {
        return Err(format!("שם image לא תקין: {image}"));
    }
    let mut a = vec!["run".into(), "--rm".into(), "-i".into(), "--name".into(), container_name(run_id), "--label".into(), format!("{DOCKER_LABEL}={}", safe_id(run_id))];
    for n in env_names {
        a.push("-e".into());
        a.push((*n).to_string());
    }
    a.push(image.into());
    a.extend(cmd.iter().cloned());
    Ok(a)
}

pub fn docker_label_filter(run_id: &str) -> String {
    format!("label={DOCKER_LABEL}={}", safe_id(run_id))
}

fn sh_quote(s: &str) -> String {
    format!("'{}'", s.replace('\'', "'\\''"))
}

pub fn wsl_pidfile(run_id: &str) -> String {
    format!("/tmp/geeknet-{}.pgid", safe_id(run_id))
}

/// `wsl.exe` arguments: run the command as its own process group and record the pgid.
pub fn wsl_run_args(run_id: &str, distro: Option<&str>, cmd: &[String]) -> Result<Vec<String>, String> {
    if cmd.is_empty() {
        return Err("חסרה פקודה להרצה ב־WSL".into());
    }
    let mut a = vec![];
    if let Some(d) = distro.filter(|d| !d.is_empty()) {
        if d.starts_with('-') || !d.chars().all(|c| c.is_ascii_alphanumeric() || "._-".contains(c)) {
            return Err(format!("שם הפצה לא תקין: {d}"));
        }
        a.push("-d".into());
        a.push(d.into());
    }
    let line = cmd.iter().map(|c| sh_quote(c)).collect::<Vec<_>>().join(" ");
    let pf = wsl_pidfile(run_id);
    // A background child of a non-interactive sh is not a group leader, so `setsid` execs in place:
    // `$!` is then both the pid and the pgid of the new session.
    let script = format!("setsid {line} & echo $! > {pf}; wait $!; rc=$?; rm -f {pf}; exit $rc");
    a.extend(["--".into(), "sh".into(), "-c".into(), script]);
    Ok(a)
}

pub fn wsl_kill_args(run_id: &str, distro: Option<&str>, signal: &str) -> Vec<String> {
    let mut a = vec![];
    if let Some(d) = distro.filter(|d| !d.is_empty()) {
        a.push("-d".into());
        a.push(d.into());
    }
    let pf = wsl_pidfile(run_id);
    // only a numeric pgid read from OUR pid file; nothing else is signalled
    let script = format!("p=$(cat {pf} 2>/dev/null); case \"$p\" in ''|*[!0-9]*) exit 3;; esac; kill -{signal} -$p 2>/dev/null; sleep 0.2; kill -0 -$p 2>/dev/null && exit 0 || exit 4");
    a.extend(["--".into(), "sh".into(), "-c".into(), script]);
    a
}

fn quiet(cmd: &mut Command) -> &mut Command {
    cmd.stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::null());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        cmd.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    cmd
}

/// Stop the containers of this run. Returns how many containers were asked to stop.
pub fn docker_stop(run_id: &str, grace: Duration) -> Result<usize, String> {
    let out = quiet(Command::new("docker").args(["ps", "-q", "--filter", &docker_label_filter(run_id)])).output().map_err(|e| format!("docker: {e}"))?;
    let ids: Vec<String> = String::from_utf8_lossy(&out.stdout).split_whitespace().filter(|s| s.chars().all(|c| c.is_ascii_hexdigit())).map(String::from).collect();
    if ids.is_empty() {
        return Ok(0);
    }
    let mut args = vec!["stop".to_string(), "--time".into(), grace.as_secs().min(60).to_string()];
    args.extend(ids.iter().cloned());
    let st = quiet(Command::new("docker").args(&args)).status().map_err(|e| format!("docker stop: {e}"))?;
    if !st.success() {
        return Err("docker stop נכשל".into());
    }
    Ok(ids.len())
}

/// TERM the run's process group inside WSL, then KILL after `grace` if it is still alive.
/// Returns true if the group was found.
pub fn wsl_stop(run_id: &str, distro: Option<&str>, grace: Duration) -> Result<bool, String> {
    // grace 0 = "stop now": KILL straight away, no polite signal.
    let first = if grace.is_zero() { "KILL" } else { "TERM" };
    let st = quiet(Command::new("wsl.exe").args(wsl_kill_args(run_id, distro, first))).status().map_err(|e| format!("wsl: {e}"))?;
    match st.code() {
        Some(3) => return Ok(false), // no pid file: nothing of ours is running
        Some(4) => return Ok(true),  // gone after TERM
        _ => {}
    }
    let deadline = std::time::Instant::now() + grace;
    while std::time::Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(300));
        let probe = quiet(Command::new("wsl.exe").args(wsl_kill_args(run_id, distro, "0"))).status().map_err(|e| format!("wsl: {e}"))?;
        if probe.code() != Some(0) {
            return Ok(true);
        }
    }
    let _ = quiet(Command::new("wsl.exe").args(wsl_kill_args(run_id, distro, "KILL"))).status();
    Ok(true)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn docker_args_label_and_no_secret_values() {
        let a = docker_run_args("1234-abcd", "python:3.12-slim", &["OTEL_EXPORTER_OTLP_HEADERS"], &["python".into(), "-V".into()]).unwrap();
        assert!(a.windows(2).any(|w| w[0] == "--label" && w[1] == "geeknet.managed=1234-abcd"));
        assert!(a.windows(2).any(|w| w[0] == "-e" && w[1] == "OTEL_EXPORTER_OTLP_HEADERS"));
        assert!(!a.iter().any(|x| x.contains("Bearer")));
        assert_eq!(docker_label_filter("1234-abcd"), "label=geeknet.managed=1234-abcd");
        assert!(docker_run_args("x", "--privileged", &[], &[]).is_err());
        assert!(docker_run_args("x", "img;rm", &[], &[]).is_err());
    }

    #[test]
    fn wsl_args_quote_and_target_only_our_group() {
        let a = wsl_run_args("r1", Some("Ubuntu-24.04"), &["echo".into(), "it's $HOME".into()]).unwrap();
        assert_eq!(&a[..2], &["-d".to_string(), "Ubuntu-24.04".to_string()]);
        let script = a.last().unwrap();
        assert!(script.starts_with("setsid 'echo' 'it'\\''s $HOME' &"));
        assert!(script.contains("/tmp/geeknet-r1.pgid"));
        let k = wsl_kill_args("r1", None, "TERM").last().unwrap().clone();
        assert!(k.contains("kill -TERM -$p"));
        assert!(!k.contains("shutdown") && !k.contains("--terminate"));
        assert!(wsl_run_args("r1", Some("-x"), &["a".into()]).is_err());
        assert_eq!(safe_id("a;b$(c)"), "abc");
    }

    #[cfg(unix)]
    #[test]
    fn wsl_script_runs_as_own_group_under_plain_sh() {
        // The same script, executed by a local sh: the pgid file appears and TERM to the group stops it.
        let id = format!("t{}", std::process::id());
        let args = wsl_run_args(&id, None, &["sleep".into(), "30".into()]).unwrap();
        let script = args.last().unwrap().clone();
        let mut child = Command::new("sh").args(["-c", &script]).spawn().unwrap();
        let pf = wsl_pidfile(&id);
        for _ in 0..50 {
            if std::path::Path::new(&pf).exists() {
                break;
            }
            std::thread::sleep(Duration::from_millis(50));
        }
        let kill = wsl_kill_args(&id, None, "TERM").last().unwrap().clone();
        let st = Command::new("sh").args(["-c", &kill]).status().unwrap();
        assert!(matches!(st.code(), Some(0) | Some(4)));
        let t0 = std::time::Instant::now();
        let _ = child.wait();
        assert!(t0.elapsed() < Duration::from_secs(10));
    }
}
