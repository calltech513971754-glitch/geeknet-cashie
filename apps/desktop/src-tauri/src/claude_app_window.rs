//! Fable in the Claude desktop app's own chat window.
//!
//! A chat in the Claude app leaves no local record the app may read (no transcript, no telemetry),
//! so the Fable reminder never fired for it. The only honest local sign is what the person sees:
//! the model picker of the open Claude window. This module asks Windows' accessibility interface
//! (UI Automation, the one screen readers use) for the names of the buttons in that window and
//! keeps exactly one thing: a short model label such as "Fable 5.2". Message text is never read
//! (only button-like controls are looked at), nothing is stored on disk and nothing leaves the PC.
//!
//! What it does NOT know: tokens, the conversation's name, or whether a request is running.
//! "Active" here means: the Claude window was in front, with Fable in its model picker, while the
//! person was at the keyboard or mouse, within the last `ACTIVE_FOR`. Status: unverified until
//! seen on a real PC (see docs/CAPABILITIES.md).

use std::sync::Mutex;
use std::time::{Duration, Instant};

/// How long after the last sighting the Claude-app conversation still counts as active.
pub const ACTIVE_FOR: Duration = Duration::from_secs(10 * 60);
/// A sighting only counts when the person touched keyboard or mouse this recently.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows reader only
pub const INPUT_WITHIN: Duration = Duration::from_secs(120);
/// A gap this long between sightings starts a new "conversation" (a new reminder round).
const NEW_ROUND_AFTER: Duration = Duration::from_secs(30 * 60);
/// Longest control name that can be a model label; anything longer is not a picker.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows reader only
const MAX_LABEL: usize = 40;

/// The model label in a control's name, when the name is a Fable model picker ("Fable 5.2",
/// "Claude Fable 5.2", "Model: Fable 5.2"). Long names are rejected so that a button quoting
/// chat text can never match.
#[cfg_attr(not(windows), allow(dead_code))] // used by the Windows reader only
pub fn fable_label(name: &str) -> Option<String> {
    let name = name.trim();
    if name.is_empty() || name.chars().count() > MAX_LABEL {
        return None;
    }
    let lower = name.to_lowercase();
    let at = lower.find("fable")?;
    // "fable" must be a word of its own, followed by a version number
    if at > 0
        && lower[..at]
            .chars()
            .next_back()
            .is_some_and(|c| c.is_alphanumeric())
    {
        return None;
    }
    let rest = lower[at + 5..].trim_start();
    let version: String = rest
        .chars()
        .take_while(|c| c.is_ascii_digit() || *c == '.')
        .collect();
    let version = version.trim_end_matches('.');
    if version.is_empty() || !version.starts_with(|c: char| c.is_ascii_digit()) {
        return None;
    }
    Some(format!("Fable {version}"))
}

/// What the reminder needs to know about the Claude app.
#[derive(Debug, Clone, PartialEq, Eq, serde::Serialize)]
pub struct AppFable {
    /// Stable for one round of use, so the pop-up chimes once per round.
    pub id: String,
    pub label: String,
}

/// Remembers the sightings; no I/O, so it is tested on every system.
#[derive(Debug, Default)]
pub struct Tracker {
    last: Option<(Instant, String)>,
    round: u64,
}

impl Tracker {
    /// Records one look at the screen: `seen` is the Fable label of the front Claude window, if any.
    pub fn observe(&mut self, now: Instant, seen: Option<String>) {
        let Some(label) = seen else { return };
        let fresh_round = match &self.last {
            Some((at, _)) => now.duration_since(*at) >= NEW_ROUND_AFTER,
            None => true,
        };
        if fresh_round {
            self.round += 1;
        }
        self.last = Some((now, label));
    }

    /// The Claude-app Fable use that still counts as active at `now`.
    pub fn active(&self, now: Instant) -> Option<AppFable> {
        let (at, label) = self.last.as_ref()?;
        (now.duration_since(*at) < ACTIVE_FOR).then(|| AppFable {
            id: format!("claude-app-{}", self.round),
            label: label.clone(),
        })
    }
}

static TRACKER: Mutex<Tracker> = Mutex::new(Tracker {
    last: None,
    round: 0,
});

/// Result of the Settings "check" button: what the app could see right now, in plain numbers.
#[derive(Debug, Clone, Default, serde::Serialize)]
pub struct Probe {
    /// false on systems where this is not built (anything but Windows).
    pub supported: bool,
    /// Visible windows that belong to the Claude app.
    pub windows: usize,
    /// Button-like controls Windows reported inside them.
    pub controls: usize,
    /// The Fable label found, if any.
    pub label: Option<String>,
    /// Whether a Claude window is the one in front right now.
    pub in_front: bool,
    pub error: Option<String>,
}

/// One background look: counts only when Claude is in front and the person is at the PC.
pub fn tick() -> Option<AppFable> {
    let now = Instant::now();
    let seen = platform::front_fable();
    let mut t = TRACKER.lock().unwrap_or_else(|e| e.into_inner());
    t.observe(now, seen);
    t.active(now)
}

/// The current state without looking at the screen again.
pub fn current() -> Option<AppFable> {
    TRACKER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .active(Instant::now())
}

/// Looks at every Claude window now, in front or not, for the Settings check button.
pub fn probe() -> Probe {
    platform::probe()
}

/// Brings the Claude app's window to the front (the banner's "open" button). The window where
/// Fable was last seen is preferred. Returns false when no Claude window is open.
pub fn focus() -> bool {
    platform::focus()
}

#[cfg(not(windows))]
mod platform {
    pub fn front_fable() -> Option<String> {
        None
    }
    pub fn focus() -> bool {
        false
    }
    pub fn probe() -> super::Probe {
        super::Probe::default()
    }
}

#[cfg(windows)]
mod platform {
    use super::{fable_label, Probe, INPUT_WITHIN};
    use windows::core::{BOOL, PWSTR};
    use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM};
    use windows::Win32::System::Com::{
        CoCreateInstance, CoInitializeEx, CLSCTX_INPROC_SERVER, COINIT_MULTITHREADED,
    };
    use windows::Win32::System::SystemInformation::GetTickCount;
    use windows::Win32::System::Threading::{
        OpenProcess, QueryFullProcessImageNameW, PROCESS_NAME_WIN32,
        PROCESS_QUERY_LIMITED_INFORMATION,
    };
    use windows::Win32::UI::Accessibility::{
        CUIAutomation, IUIAutomation, TreeScope_Descendants, UIA_ButtonControlTypeId,
        UIA_ComboBoxControlTypeId, UIA_ControlTypePropertyId, UIA_MenuItemControlTypeId,
        UIA_NamePropertyId, UIA_SplitButtonControlTypeId,
    };
    use windows::Win32::UI::Input::KeyboardAndMouse::{GetLastInputInfo, LASTINPUTINFO};
    use std::sync::atomic::{AtomicIsize, Ordering};
    use windows::Win32::UI::WindowsAndMessaging::{
        EnumWindows, GetForegroundWindow, GetWindowTextLengthW, GetWindowThreadProcessId, IsIconic,
        IsWindow, IsWindowVisible, SetForegroundWindow, ShowWindow, SW_RESTORE,
    };

    /// The Claude window where Fable was last seen (0 = none yet).
    static LAST_SEEN: AtomicIsize = AtomicIsize::new(0);

    /// True when the window belongs to the Claude desktop app (its program file is claude.exe).
    fn is_claude(hwnd: HWND) -> bool {
        let mut pid = 0u32;
        // SAFETY: plain Win32 queries on a window handle; a stale handle only makes them fail.
        unsafe {
            GetWindowThreadProcessId(hwnd, Some(&mut pid));
            if pid == 0 {
                return false;
            }
            let Ok(process) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else {
                return false;
            };
            let mut buf = [0u16; 1024];
            let mut len = buf.len() as u32;
            let ok = QueryFullProcessImageNameW(
                process,
                PROCESS_NAME_WIN32,
                PWSTR(buf.as_mut_ptr()),
                &mut len,
            )
            .is_ok();
            let _ = CloseHandle(process);
            if !ok {
                return false;
            }
            let path = String::from_utf16_lossy(&buf[..len as usize]).to_lowercase();
            path.rsplit(['\\', '/']).next() == Some("claude.exe")
        }
    }

    fn person_is_here() -> bool {
        let mut info = LASTINPUTINFO {
            cbSize: std::mem::size_of::<LASTINPUTINFO>() as u32,
            dwTime: 0,
        };
        // SAFETY: `info` is a correctly sized LASTINPUTINFO.
        unsafe {
            if !GetLastInputInfo(&mut info).as_bool() {
                return false;
            }
            u128::from(GetTickCount().wrapping_sub(info.dwTime)) < INPUT_WITHIN.as_millis()
        }
    }

    fn automation() -> windows::core::Result<IUIAutomation> {
        // SAFETY: standard COM start-up for this thread; a repeated call is harmless.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER)
        }
    }

    /// Names of the button-like controls of one window: (how many, the Fable label if one is there).
    fn scan(uia: &IUIAutomation, hwnd: HWND) -> windows::core::Result<(usize, Option<String>)> {
        // SAFETY: UI Automation COM calls on objects owned here; one cached query, no per-element round trips.
        unsafe {
            let root = uia.ElementFromHandle(hwnd)?;
            let cache = uia.CreateCacheRequest()?;
            cache.AddProperty(UIA_NamePropertyId)?;
            cache.AddProperty(UIA_ControlTypePropertyId)?;
            let all =
                root.FindAllBuildCache(TreeScope_Descendants, &uia.CreateTrueCondition()?, &cache)?;
            let mut controls = 0usize;
            let mut label = None;
            for i in 0..all.Length()? {
                let el = all.GetElement(i)?;
                let kind = el.CachedControlType()?;
                if ![
                    UIA_ButtonControlTypeId,
                    UIA_ComboBoxControlTypeId,
                    UIA_MenuItemControlTypeId,
                    UIA_SplitButtonControlTypeId,
                ]
                .contains(&kind)
                {
                    continue; // text, documents and lists hold message content: never read
                }
                controls += 1;
                if label.is_none() {
                    label = fable_label(&el.CachedName()?.to_string());
                }
            }
            Ok((controls, label))
        }
    }

    pub fn front_fable() -> Option<String> {
        // SAFETY: returns a handle or null.
        let front = unsafe { GetForegroundWindow() };
        if front.is_invalid() || !is_claude(front) || !person_is_here() {
            return None;
        }
        let label = scan(&automation().ok()?, front).ok()?.1;
        if label.is_some() {
            LAST_SEEN.store(front.0 as isize, Ordering::Relaxed);
        }
        label
    }

    pub fn focus() -> bool {
        let last = HWND(LAST_SEEN.load(Ordering::Relaxed) as *mut core::ffi::c_void);
        let mut list: Vec<HWND> = Vec::new();
        // SAFETY: window handle queries; the callback only pushes into `list`, which outlives EnumWindows.
        unsafe {
            let target = if !last.is_invalid() && IsWindow(Some(last)).as_bool() && is_claude(last) {
                Some(last)
            } else {
                let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize));
                // helper windows have no title; the app's real window does
                list.into_iter().find(|h| GetWindowTextLengthW(*h) > 0)
            };
            let Some(hwnd) = target else { return false };
            if IsIconic(hwnd).as_bool() {
                let _ = ShowWindow(hwnd, SW_RESTORE);
            }
            SetForegroundWindow(hwnd).as_bool()
        }
    }

    unsafe extern "system" fn collect(hwnd: HWND, out: LPARAM) -> BOOL {
        // SAFETY: `out` is the Vec passed by `probe` below and outlives EnumWindows.
        let list = unsafe { &mut *(out.0 as *mut Vec<HWND>) };
        if unsafe { IsWindowVisible(hwnd) }.as_bool() && is_claude(hwnd) {
            list.push(hwnd);
        }
        BOOL(1)
    }

    pub fn probe() -> Probe {
        let mut p = Probe {
            supported: true,
            ..Probe::default()
        };
        let mut list: Vec<HWND> = Vec::new();
        // SAFETY: the callback only pushes into `list`, which lives until EnumWindows returns.
        unsafe {
            let _ = EnumWindows(Some(collect), LPARAM(&mut list as *mut _ as isize));
            let front = GetForegroundWindow();
            p.in_front = !front.is_invalid() && is_claude(front);
        }
        p.windows = list.len();
        let uia = match automation() {
            Ok(u) => u,
            Err(e) => {
                p.error = Some(e.message());
                return p;
            }
        };
        for hwnd in list {
            match scan(&uia, hwnd) {
                Ok((n, label)) => {
                    p.controls += n;
                    p.label = p.label.or(label);
                }
                Err(e) => p.error = Some(e.message()),
            }
        }
        p
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn label_only_from_short_picker_names() {
        assert_eq!(fable_label("Fable 5.2").as_deref(), Some("Fable 5.2"));
        assert_eq!(
            fable_label("Claude Fable 5.2").as_deref(),
            Some("Fable 5.2")
        );
        assert_eq!(fable_label("Model: Fable 5").as_deref(), Some("Fable 5"));
        assert_eq!(fable_label("  fable 5.1 ").as_deref(), Some("Fable 5.1"));
        // other models, no version, a word that merely contains it, or chat-length text
        assert_eq!(fable_label("Opus 5.5"), None);
        assert_eq!(fable_label("Fable"), None);
        assert_eq!(fable_label("Fables 5.2"), None);
        assert_eq!(fable_label("Unfable 5.2"), None);
        assert_eq!(
            fable_label("Copy the reply that mentions Fable 5.2 and the other models"),
            None
        );
        assert_eq!(fable_label(""), None);
    }

    #[test]
    fn active_ten_minutes_after_the_last_sighting_only() {
        let t0 = Instant::now();
        let mut t = Tracker::default();
        assert_eq!(t.active(t0), None);
        t.observe(t0, None);
        assert_eq!(t.active(t0), None);
        t.observe(t0, Some("Fable 5.2".into()));
        let a = t.active(t0 + Duration::from_secs(60)).unwrap();
        assert_eq!(a.label, "Fable 5.2");
        // a look that sees nothing (another window in front) does not end it early, time does
        t.observe(t0 + Duration::from_secs(120), None);
        assert!(t.active(t0 + Duration::from_secs(9 * 60)).is_some());
        assert_eq!(t.active(t0 + ACTIVE_FOR), None);
    }

    #[test]
    fn a_long_break_starts_a_new_round() {
        let t0 = Instant::now();
        let mut t = Tracker::default();
        t.observe(t0, Some("Fable 5.2".into()));
        let first = t.active(t0).unwrap().id;
        t.observe(t0 + Duration::from_secs(5 * 60), Some("Fable 5.2".into()));
        assert_eq!(
            t.active(t0 + Duration::from_secs(5 * 60)).unwrap().id,
            first
        );
        let later = t0 + Duration::from_secs(5 * 60) + NEW_ROUND_AFTER;
        t.observe(later, Some("Fable 5.2".into()));
        assert_ne!(t.active(later).unwrap().id, first);
    }
}
