//! Managed launcher (spec §9).
//!
//! We only ever stop processes we started ourselves. We hold the OS handle of the child for
//! its whole life, so a recycled PID can never be mistaken for ours:
//! * Unix: the child leads a new process group; stop = SIGTERM to the group, bounded wait,
//!   then explicit escalation to SIGKILL. A PGID cannot be reused while any member is alive.
//! * Windows: the child is assigned to a Job Object created with KILL_ON_JOB_CLOSE; stop =
//!   CTRL_BREAK to its console process group (best effort), bounded wait, then
//!   TerminateJobObject, which ends the child and every descendant in the job.
//!
//! Never kills by process name. Never touches processes outside the owned tree.

pub mod runtime;

use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

#[derive(Debug, thiserror::Error)]
pub enum LaunchError {
    #[error("io: {0}")]
    Io(#[from] std::io::Error),
    #[error("os: {0}")]
    Os(String),
    #[error("program not found: {0} (searched PATH and: {1})")]
    NotFound(String, String),
}

/// Extra places where CLI tools commonly live but which a GUI app's PATH may miss.
fn search_dirs() -> Vec<std::path::PathBuf> {
    let mut v: Vec<std::path::PathBuf> = std::env::var_os("PATH").map(|p| std::env::split_paths(&p).collect()).unwrap_or_default();
    let home = std::env::var_os("USERPROFILE").or_else(|| std::env::var_os("HOME")).map(std::path::PathBuf::from);
    if let Some(h) = &home {
        v.push(h.join(".local").join("bin")); // Claude Code native installer
        v.push(h.join(".claude").join("local"));
    }
    if let Some(a) = std::env::var_os("APPDATA") {
        v.push(std::path::PathBuf::from(a).join("npm")); // npm global shims on Windows
    }
    if let Some(l) = std::env::var_os("LOCALAPPDATA") {
        v.push(std::path::PathBuf::from(l).join("Programs"));
    }
    v
}

/// Resolve a program name like Windows' shell does (PATH × PATHEXT), plus common tool dirs.
/// A path with a separator is used as given if it exists.
pub fn resolve_program(program: &str) -> Option<std::path::PathBuf> {
    let p = std::path::Path::new(program);
    let exts: Vec<String> = if cfg!(windows) {
        let pe = std::env::var("PATHEXT").unwrap_or_else(|_| ".COM;.EXE;.BAT;.CMD".into());
        let mut e: Vec<String> = pe.split(';').filter(|x| !x.is_empty()).map(|x| x.to_ascii_lowercase()).collect();
        e.insert(0, String::new());
        e
    } else {
        vec![String::new()]
    };
    let is_file = |c: &std::path::Path| c.is_file();
    let try_base = |base: &std::path::Path| -> Option<std::path::PathBuf> {
        for e in &exts {
            let c = if e.is_empty() { base.to_path_buf() } else { std::path::PathBuf::from(format!("{}{}", base.display(), e)) };
            // on Windows an extension-less file is not executable; require an extension unless given
            if cfg!(windows) && e.is_empty() && base.extension().is_none() {
                continue;
            }
            if is_file(&c) {
                return Some(c);
            }
        }
        None
    };
    if p.components().count() > 1 || p.is_absolute() {
        return try_base(p);
    }
    search_dirs().into_iter().find_map(|d| try_base(&d.join(program)))
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum StopOutcome {
    /// Exited during the grace period after the polite signal.
    Graceful(Option<i32>),
    /// Had to be force-terminated after the grace period.
    Forced,
    /// Was already finished before the stop request.
    AlreadyExited(Option<i32>),
}

pub struct ManagedProcess {
    child: Child,
    #[cfg(windows)]
    job: windows_sys::Win32::Foundation::HANDLE,
    finished: Option<ExitStatus>,
}

// The job handle is only used from the owning thread through &mut self.
#[cfg(windows)]
unsafe impl Send for ManagedProcess {}

impl ManagedProcess {
    pub fn spawn(program: &str, args: &[String], cwd: Option<&std::path::Path>, env: &[(String, String)]) -> Result<Self, LaunchError> {
        Self::spawn_opts(program, args, cwd, env, false)
    }

    /// `interactive`: on Windows the tool gets its own console window (needed for TUIs such as
    /// Claude Code when started from the GUI); elsewhere stdin is inherited instead of null.
    pub fn spawn_opts(program: &str, args: &[String], cwd: Option<&std::path::Path>, env: &[(String, String)], interactive: bool) -> Result<Self, LaunchError> {
        let resolved = resolve_program(program).ok_or_else(|| LaunchError::NotFound(program.to_string(), search_dirs().iter().map(|d| d.display().to_string()).collect::<Vec<_>>().join("; ")))?;
        let ext = resolved.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
        let mut cmd = if cfg!(windows) && (ext == "cmd" || ext == "bat") {
            // npm shims are batch files: run them through cmd.exe explicitly.
            let mut c = Command::new(std::env::var("ComSpec").unwrap_or_else(|_| "cmd.exe".into()));
            c.arg("/d").arg("/c").arg(&resolved);
            c
        } else {
            Command::new(&resolved)
        };
        cmd.args(args);
        if !interactive {
            cmd.stdin(Stdio::null());
        }
        if let Some(c) = cwd {
            cmd.current_dir(c);
        }
        for (k, v) in env {
            cmd.env(k, v);
        }
        Self::spawn_with(cmd, interactive)
    }

    pub fn spawn_cmd(cmd: Command) -> Result<Self, LaunchError> {
        Self::spawn_with(cmd, false)
    }

    #[cfg(unix)]
    fn spawn_with(mut cmd: Command, _interactive: bool) -> Result<Self, LaunchError> {
        use std::os::unix::process::CommandExt;
        cmd.process_group(0);
        let child = cmd.spawn()?;
        Ok(ManagedProcess { child, finished: None })
    }

    #[cfg(windows)]
    fn spawn_with(mut cmd: Command, interactive: bool) -> Result<Self, LaunchError> {
        use std::os::windows::io::AsRawHandle;
        use std::os::windows::process::CommandExt;
        use windows_sys::Win32::System::JobObjects::*;
        use windows_sys::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
        unsafe {
            let job = CreateJobObjectW(std::ptr::null(), std::ptr::null());
            if job.is_null() {
                return Err(LaunchError::Os(format!("CreateJobObjectW: {}", std::io::Error::last_os_error())));
            }
            let mut info: JOBOBJECT_EXTENDED_LIMIT_INFORMATION = std::mem::zeroed();
            info.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE;
            let ok = SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                &info as *const _ as *const core::ffi::c_void,
                std::mem::size_of::<JOBOBJECT_EXTENDED_LIMIT_INFORMATION>() as u32,
            );
            if ok == 0 {
                windows_sys::Win32::Foundation::CloseHandle(job);
                return Err(LaunchError::Os(format!("SetInformationJobObject: {}", std::io::Error::last_os_error())));
            }
            cmd.creation_flags(CREATE_NEW_PROCESS_GROUP | if interactive { windows_sys::Win32::System::Threading::CREATE_NEW_CONSOLE } else { 0 });
            let mut child = cmd.spawn()?;
            // Known limitation: a child that spawns descendants in its first instructions,
            // before this call, could leave them outside the job. Documented in docs/CAPABILITIES.md.
            if AssignProcessToJobObject(job, child.as_raw_handle() as _) == 0 {
                let e = std::io::Error::last_os_error();
                let _ = child.kill();
                windows_sys::Win32::Foundation::CloseHandle(job);
                return Err(LaunchError::Os(format!("AssignProcessToJobObject: {e}")));
            }
            Ok(ManagedProcess { child, job, finished: None })
        }
    }

    pub fn pid(&self) -> u32 {
        self.child.id()
    }

    pub fn try_wait(&mut self) -> std::io::Result<Option<ExitStatus>> {
        if let Some(s) = self.finished {
            return Ok(Some(s));
        }
        let r = self.child.try_wait()?;
        self.finished = r;
        Ok(r)
    }

    fn wait_for(&mut self, d: Duration) -> std::io::Result<Option<ExitStatus>> {
        let t = Instant::now();
        loop {
            if let Some(s) = self.try_wait()? {
                return Ok(Some(s));
            }
            if t.elapsed() >= d {
                return Ok(None);
            }
            std::thread::sleep(Duration::from_millis(25));
        }
    }

    /// Polite stop, bounded wait, then explicit forced termination of the whole owned tree.
    pub fn stop(&mut self, grace: Duration) -> Result<StopOutcome, LaunchError> {
        if let Some(s) = self.try_wait()? {
            // the leader is gone; still clean up any descendants left in the group/job
            self.force_tree();
            return Ok(StopOutcome::AlreadyExited(s.code()));
        }
        self.polite();
        if let Some(s) = self.wait_for(grace)? {
            self.force_tree();
            return Ok(StopOutcome::Graceful(s.code()));
        }
        self.force_tree();
        let _ = self.wait_for(Duration::from_secs(5))?;
        Ok(StopOutcome::Forced)
    }

    /// "Stop now": no polite signal and no grace period. The whole owned tree (process group on
    /// Unix, Job Object on Windows) is force-terminated at once.
    pub fn kill_now(&mut self) -> Result<StopOutcome, LaunchError> {
        if let Some(s) = self.try_wait()? {
            self.force_tree();
            return Ok(StopOutcome::AlreadyExited(s.code()));
        }
        self.force_tree();
        let _ = self.wait_for(Duration::from_secs(5))?;
        Ok(StopOutcome::Forced)
    }

    #[cfg(unix)]
    fn polite(&mut self) {
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGTERM);
        }
    }

    #[cfg(unix)]
    fn force_tree(&mut self) {
        unsafe {
            libc::kill(-(self.child.id() as i32), libc::SIGKILL);
        }
    }

    #[cfg(windows)]
    fn polite(&mut self) {
        // Works only when we share a console with the target; a GUI host often does not.
        // Failure is fine: the bounded wait then escalates to TerminateJobObject.
        unsafe {
            windows_sys::Win32::System::Console::GenerateConsoleCtrlEvent(windows_sys::Win32::System::Console::CTRL_BREAK_EVENT, self.child.id());
        }
    }

    #[cfg(windows)]
    fn force_tree(&mut self) {
        unsafe {
            windows_sys::Win32::System::JobObjects::TerminateJobObject(self.job, 1);
        }
    }
}

impl Drop for ManagedProcess {
    fn drop(&mut self) {
        #[cfg(windows)]
        unsafe {
            // KILL_ON_JOB_CLOSE: closing our handle ends anything still in the job.
            windows_sys::Win32::Foundation::CloseHandle(self.job);
        }
        let _ = self.child.try_wait();
    }
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;
    use std::io::Read;

    fn alive(pid: i32) -> bool {
        unsafe { libc::kill(pid, 0) == 0 }
    }

    #[test]
    fn graceful_stop_when_child_handles_sigterm() {
        let mut p = ManagedProcess::spawn("sh", &["-c".into(), "trap 'exit 0' TERM; while true; do sleep 0.05; done".into()], None, &[]).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(p.stop(Duration::from_secs(3)).unwrap(), StopOutcome::Graceful(Some(0)));
    }

    #[test]
    fn forced_stop_kills_descendants_only_in_owned_tree() {
        // an unrelated process that must survive
        let mut outsider = std::process::Command::new("sleep").arg("30").spawn().unwrap();
        let mut cmd = Command::new("sh");
        cmd.args(["-c", "trap '' TERM; sleep 30 & echo $!; wait"]).stdout(Stdio::piped());
        let mut p = ManagedProcess::spawn_cmd(cmd).unwrap();
        let mut out = p.child.stdout.take().unwrap();
        let mut buf = [0u8; 32];
        let n = out.read(&mut buf).unwrap();
        let grandchild: i32 = String::from_utf8_lossy(&buf[..n]).trim().parse().unwrap();
        assert!(alive(grandchild));
        let r = p.stop(Duration::from_millis(300)).unwrap();
        assert!(matches!(r, StopOutcome::Forced | StopOutcome::Graceful(_)), "{r:?}");
        std::thread::sleep(Duration::from_millis(200));
        // grandchild is a zombie or gone; either way it no longer runs. Check /proc state.
        let st = std::fs::read_to_string(format!("/proc/{grandchild}/stat")).unwrap_or_default();
        assert!(st.is_empty() || st.contains(" Z "), "grandchild still running: {st}");
        assert!(outsider.try_wait().unwrap().is_none(), "outsider must not be touched");
        outsider.kill().unwrap();
        let _ = outsider.wait();
    }

    #[test]
    fn resolves_programs_on_path_and_reports_missing() {
        assert!(resolve_program("sh").is_some());
        assert!(resolve_program("/bin/sh").is_some());
        match ManagedProcess::spawn("definitely-not-a-real-tool-xyz", &[], None, &[]) {
            Err(LaunchError::NotFound(p, dirs)) => {
                assert_eq!(p, "definitely-not-a-real-tool-xyz");
                assert!(dirs.contains(".local"));
            }
            Err(e) => panic!("unexpected error {e}"),
            Ok(_) => panic!("must not start"),
        }
    }

    #[test]
    fn kill_now_terminates_tree_without_grace() {
        // The child ignores SIGTERM; kill_now must not wait for a grace period.
        let mut p = ManagedProcess::spawn("sh", &["-c".into(), "trap '' TERM; sleep 30 & wait".into()], None, &[]).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        let t = Instant::now();
        assert_eq!(p.kill_now().unwrap(), StopOutcome::Forced);
        assert!(t.elapsed() < Duration::from_secs(3), "took {:?}", t.elapsed());
        assert!(p.try_wait().unwrap().is_some());
    }

    #[test]
    fn stop_after_exit_reports_already_exited() {
        let mut p = ManagedProcess::spawn("true", &[], None, &[]).unwrap();
        std::thread::sleep(Duration::from_millis(200));
        assert_eq!(p.stop(Duration::from_secs(1)).unwrap(), StopOutcome::AlreadyExited(Some(0)));
    }
}

#[cfg(all(test, windows))]
mod windows_tests {
    use super::*;

    fn pid_running(pid: u32) -> bool {
        let out = std::process::Command::new("tasklist").args(["/FI", &format!("PID eq {pid}"), "/NH"]).output().unwrap();
        String::from_utf8_lossy(&out.stdout).contains(&pid.to_string())
    }

    #[test]
    fn resolves_cmd_shims_via_pathext() {
        let dir = std::env::temp_dir().join(format!("gn-shim-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("fake-tool.cmd"), "@echo off\r\nexit /b 0\r\n").unwrap();
        let r = resolve_program(&dir.join("fake-tool").to_string_lossy()).expect("resolves .cmd");
        assert_eq!(r.extension().unwrap().to_ascii_lowercase(), "cmd");
        let mut p = ManagedProcess::spawn(&dir.join("fake-tool").to_string_lossy(), &[], None, &[]).unwrap();
        std::thread::sleep(Duration::from_millis(1500));
        assert!(matches!(p.stop(Duration::from_secs(1)).unwrap(), StopOutcome::AlreadyExited(_)));
        assert!(resolve_program("cmd").is_some(), "cmd.exe found via PATH + PATHEXT");
    }

    #[test]
    fn job_object_stops_child_and_grandchild_only() {
        let outsider = std::process::Command::new("ping").args(["-n", "60", "127.0.0.1"]).spawn().unwrap();
        let dir = std::env::temp_dir().join(format!("gn-launch-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let pidfile = dir.join("gc.pid");
        let script = format!(
            "$p = Start-Process -FilePath ping -ArgumentList '-n','60','127.0.0.1' -PassThru -WindowStyle Hidden; Set-Content -Path '{}' -Value $p.Id; Start-Sleep -Seconds 60",
            pidfile.display()
        );
        let mut p = ManagedProcess::spawn("powershell", &["-NoProfile".into(), "-Command".into(), script], None, &[]).unwrap();
        let mut gc = None;
        // PowerShell cold start on a busy CI runner can exceed 10 s; wait up to 60 s for the pid file.
        for _ in 0..600 {
            if let Ok(s) = std::fs::read_to_string(&pidfile) {
                if let Ok(v) = s.trim().parse::<u32>() {
                    gc = Some(v);
                    break;
                }
            }
            std::thread::sleep(Duration::from_millis(100));
        }
        let gc = gc.expect("grandchild pid");
        assert!(pid_running(gc));
        let r = p.stop(Duration::from_secs(2)).unwrap();
        assert!(matches!(r, StopOutcome::Forced | StopOutcome::Graceful(_)), "{r:?}");
        std::thread::sleep(Duration::from_millis(500));
        assert!(!pid_running(gc), "grandchild in the job must be gone");
        assert!(pid_running(outsider.id()), "outsider must survive");
        let mut o = outsider;
        let _ = o.kill();
    }
}
