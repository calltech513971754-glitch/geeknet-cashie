//! Commands around a client report: the logos in its head, what the customer's version shows, and the printed file on its
//! way out (open, approve, share). Nothing here sends anything: a WhatsApp chat or a mail draft opens, and the person
//! presses send there. The rules are in geeknet_core::reportshare.

use crate::biz_cmds::ACTOR;
use crate::{err, AppState, CmdResult};
use geeknet_core::logoplace::{LogoPair, ReportLogos};
use geeknet_core::report::CustomerOptions;
use geeknet_core::reportshare::{clean_up, eml_draft, file_stem, private_copy, recipients, report_file, whatsapp_number, whatsapp_url, FileState, ShareDraft};
use geeknet_core::store::{Result as StoreResult, Store};
use serde::Serialize;
use std::path::{Path, PathBuf};
use tauri::{AppHandle, Manager, State};

/// Every use of the reports folder also clears old mail drafts and old private copies.
pub(crate) fn reports_dir(state: &AppState) -> CmdResult<PathBuf> {
    let dir = state.inner.lock().map_err(err)?.data_dir.join("reports");
    std::fs::create_dir_all(&dir).map_err(err)?;
    clean_up(&dir, &copies_dir(&dir), std::time::SystemTime::now());
    Ok(dir)
}

/// The files that were opened or handed over from here, beside the reports folder.
fn copies_dir(reports: &Path) -> PathBuf {
    reports.with_file_name("report-copies")
}

/// Long work on a thread and a database connection of its own, so neither the window nor another command waits for it.
pub(crate) async fn in_background<R: Send + 'static>(app: AppHandle, f: impl FnOnce(&Store) -> StoreResult<R> + Send + 'static) -> CmdResult<R> {
    tauri::async_runtime::spawn_blocking(move || {
        let path = {
            let state = app.state::<AppState>();
            let g = state.inner.lock().map_err(err)?;
            g.data_dir.join(if g.demo { "demo.sqlite" } else { "cashier.sqlite" })
        };
        f(&Store::open(&path).map_err(err)?).map_err(err)
    })
    .await
    .map_err(err)?
}

#[tauri::command]
pub fn report_logos(state: State<AppState>, client_id: i64) -> CmdResult<ReportLogos> {
    state.store(|s| s.report_logos(client_id))
}

#[tauri::command]
pub fn save_logo_places(state: State<AppState>, client_id: i64, places: LogoPair) -> CmdResult<()> {
    state.store(|s| s.save_logo_places(client_id, &places, ACTOR))
}

#[tauri::command]
pub fn get_customer_options(state: State<AppState>) -> CmdResult<CustomerOptions> {
    state.store(|s| s.customer_options())
}

#[tauri::command]
pub fn set_customer_options(state: State<AppState>, options: CustomerOptions) -> CmdResult<()> {
    state.store(|s| s.set_customer_options(&options))
}

#[tauri::command]
pub fn report_file_state(state: State<AppState>, id: i64) -> CmdResult<FileState> {
    let dir = reports_dir(&state)?;
    state.store(|s| s.report_file_state(id, &dir))
}

/// Opens the printed file in the computer's PDF program and remembers which bytes he was shown.
#[tauri::command]
pub fn open_report_pdf(state: State<AppState>, id: i64) -> CmdResult<FileState> {
    let dir = reports_dir(&state)?;
    let row = state.store(|s| s.get_report(id))?;
    let path = report_file(&dir, &row).ok_or("קובץ ה־PDF לא נמצא. צריך לשמור אותו שוב.")?;
    let bytes = std::fs::read(&path).map_err(err)?;
    // he sees exactly the bytes that he can approve next
    let shown = private_copy(&copies_dir(&dir), &file_stem(&row), &bytes).map_err(err)?;
    open_file(&shown).map_err(|e| format!("ה־PDF לא נפתח ({e}). אפשר לפתוח אותו מתיקיית הדוחות."))?;
    state.store(|s| {
        s.report_opened(id, &bytes)?;
        s.report_file_state(id, &dir)
    })
}

#[tauri::command]
pub fn approve_report_pdf(state: State<AppState>, id: i64) -> CmdResult<FileState> {
    let dir = reports_dir(&state)?;
    state.store(|s| s.approve_report_file(id, &dir, ACTOR))
}

#[tauri::command]
pub fn report_share_draft(state: State<AppState>, id: i64) -> CmdResult<ShareDraft> {
    state.store(|s| s.share_draft(id))
}

#[derive(Debug, Serialize)]
pub struct Prepared {
    /// WhatsApp: the file is on the clipboard and waits for Ctrl+V.
    copied: bool,
    /// The chat or the mail program was opened. False = `reason` says why, and the file waits in the reports folder.
    opened: bool,
    reason: Option<String>,
}

/// Prepares the approved file for sending. `internal_ok`: his second press on a report that is not the customer's version.
#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn share_report(window: tauri::WebviewWindow, state: State<AppState>, id: i64, channel: String, to: String, subject: String, text: String, internal_ok: bool) -> CmdResult<Prepared> {
    let dir = reports_dir(&state)?;
    let (row, bytes) = state.store(|s| s.approved_file(id, &dir))?;
    if !row.for_customer() && !internal_ok {
        return Err("זה הדוח הפנימי, עם עלויות. צריך לאשר את השיתוף שלו במפורש.".into());
    }
    let done = match channel.as_str() {
        "whatsapp" => {
            let phone = if to.trim().is_empty() { None } else { Some(whatsapp_number(&to).map_err(err)?) };
            let url = whatsapp_url(phone.as_deref(), &text).map_err(err)?;
            let copied = private_copy(&copies_dir(&dir), &file_stem(&row), &bytes).map_err(err).and_then(|p| copy_file(&window, &p));
            let opened = crate::biz_cmds::shell_open(&url);
            Prepared { copied: copied.is_ok(), opened: opened.is_ok(), reason: copied.err().or(opened.err()) }
        }
        "mail" => {
            let to = recipients(&to).map_err(err)?;
            let stem = file_stem(&row);
            let eml = dir.join(format!("{stem}.eml"));
            std::fs::write(&eml, eml_draft(&to, &subject, &text, &format!("{stem}.pdf"), &bytes)).map_err(err)?;
            let opened = open_file(&eml);
            Prepared { copied: false, opened: opened.is_ok(), reason: opened.err() }
        }
        _ => return Err("ערוץ לא מוכר".into()),
    };
    state.store(|s| s.report_shared(&row, &channel, ACTOR))?;
    Ok(done)
}

/// With the program that this computer uses for such files.
fn open_file(path: &Path) -> CmdResult<()> {
    #[cfg(windows)]
    {
        win::open(path)
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(path).spawn().map(|_| ()).map_err(err)
    }
}

fn copy_file(window: &tauri::WebviewWindow, path: &Path) -> CmdResult<()> {
    #[cfg(windows)]
    {
        win::copy(window.hwnd().map_err(err)?, path)
    }
    #[cfg(not(windows))]
    {
        let _ = (window, path);
        Err("העתקת קובץ זמינה רק ב־Windows".into())
    }
}

#[cfg(windows)]
mod win {
    use std::path::Path;
    use windows::core::{HSTRING, PCWSTR};
    use windows::Win32::Foundation::{GlobalFree, HANDLE, HWND};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GlobalAlloc, GlobalLock, GlobalUnlock, GMEM_MOVEABLE};
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

    /// The clipboard format of a list of files, as Explorer copies them.
    const CF_HDROP: u32 = 15;

    pub fn open(path: &Path) -> Result<(), String> {
        let file = HSTRING::from(path.as_os_str());
        // SAFETY: `file` is a zero-ended string that lives over the call; the other pointers may be null.
        let r = unsafe { ShellExecuteW(None, PCWSTR::null(), &file, PCWSTR::null(), PCWSTR::null(), SW_SHOWNORMAL) };
        // a value above 32 means that it worked; 31 = no program is set for this kind of file
        match r.0 as usize {
            n if n > 32 => Ok(()),
            31 => Err("אין במחשב תוכנה שמוגדרת לסוג הקובץ הזה".into()),
            n => Err(format!("קוד {n} של Windows")),
        }
    }

    pub fn copy(owner: HWND, path: &Path) -> Result<(), String> {
        let data = geeknet_core::reportshare::hdrop(&path.to_string_lossy());
        // another program can hold the clipboard for a moment
        // SAFETY: `owner` is the app's own open window.
        let mut tries = 0;
        while let Err(e) = unsafe { OpenClipboard(Some(owner)) } {
            tries += 1;
            if tries == 10 {
                return Err(format!("לוח ההעתקה תפוס: {e}"));
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        let r = put(&data);
        // SAFETY: opened above by this thread.
        let _ = unsafe { CloseClipboard() };
        r.map_err(|e| format!("הקובץ לא הועתק: {e}"))
    }

    fn put(data: &[u8]) -> windows::core::Result<()> {
        // SAFETY: the block is as long as `data` and is locked while it is written. Windows owns it after a
        // successful SetClipboardData, so it is freed here only when that failed.
        unsafe {
            EmptyClipboard()?;
            let block = GlobalAlloc(GMEM_MOVEABLE, data.len())?;
            let to = GlobalLock(block);
            if to.is_null() {
                let e = windows::core::Error::from_thread();
                let _ = GlobalFree(Some(block));
                return Err(e);
            }
            std::ptr::copy_nonoverlapping(data.as_ptr(), to.cast::<u8>(), data.len());
            let _ = GlobalUnlock(block); // "fails" with no error when the count reaches zero
            if let Err(e) = SetClipboardData(CF_HDROP, Some(HANDLE(block.0))) {
                let _ = GlobalFree(Some(block));
                return Err(e);
            }
            Ok(())
        }
    }
}
