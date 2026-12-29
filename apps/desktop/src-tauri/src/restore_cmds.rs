//! Restore a backup from inside the app: the list, the check before the question, the request
//! (applied on the next start by `geeknet_core::restore`), and the result after the restart.

use super::{err, AppState, CmdResult};
use geeknet_core::restore;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use tauri::{AppHandle, State};

/// One check or restore at a time: both use the same working copy.
static BUSY: Mutex<()> = Mutex::new(());

fn data_dir(state: &AppState) -> CmdResult<PathBuf> {
    Ok(state.inner.lock().map_err(err)?.data_dir.clone())
}

/// The disk work of a large database must not hold the window.
async fn off_thread<T: Send + 'static>(f: impl FnOnce() -> Result<T, restore::RestoreError> + Send + 'static) -> CmdResult<T> {
    tauri::async_runtime::spawn_blocking(move || {
        let _one = BUSY.try_lock().map_err(|_| "בדיקה או שחזור אחר עדיין לא הסתיימו. צריך להמתין רגע ולנסות שוב.".to_string())?;
        f().map_err(err)
    })
    .await
    .map_err(err)?
}

/// Runs first on every start. An error stops the start: opening the app without its data would
/// make a new, empty database in its place.
pub fn on_start(app: &AppHandle, dir: &Path) -> Result<(), Box<dyn std::error::Error>> {
    if let Some(r) = restore::apply_pending(dir, std::time::Duration::from_secs(15)) {
        let (title, body) = toast(&r);
        let _ = super::notify_user(app.clone(), title, body);
    }
    if restore::today_is_aside(dir) {
        return Err("the data file is held by another program; close it and start the app again".into());
    }
    Ok(())
}

fn toast(r: &restore::RestoreResult) -> (String, String) {
    if r.ok {
        ("הגיבוי שוחזר".into(), "הנתונים שהיו לפני השחזור נשמרו בתיקיית הגיבויים.".into())
    } else {
        ("השחזור לא בוצע".into(), format!("הנתונים הנוכחיים נשארו כמו שהיו. {}", r.error.as_deref().unwrap_or("")))
    }
}

#[tauri::command]
pub async fn list_backups(state: State<'_, AppState>) -> CmdResult<Vec<restore::BackupInfo>> {
    restore::list_backups(&data_dir(&state)?).map_err(err)
}

/// What is in the backup and what is in the app now, for the question before the restore.
#[tauri::command]
pub async fn check_backup(state: State<'_, AppState>, file: String) -> CmdResult<Value> {
    let dir = data_dir(&state)?;
    off_thread(move || {
        let (info, inside) = restore::check_backup(&dir, &file)?;
        // when today's data cannot be read, the question still comes up, with "not known"
        Ok(json!({ "info": info, "backup": inside, "now": restore::live_contents(&dir).ok() }))
    })
    .await
}

/// Check the backup again, leave it ready for the next start, and restart the app.
#[tauri::command]
pub async fn restore_backup(app: AppHandle, state: State<'_, AppState>, file: String) -> CmdResult<()> {
    let active = state.runs.lock().map_err(err)?.len();
    if active > 0 {
        return Err(format!("ריצות מנוהלות פעילות עכשיו: {active}. לפני השחזור צריך לעצור הכל במסך סוכנים, או להמתין לסיום."));
    }
    let dir = data_dir(&state)?;
    off_thread(move || restore::stage(&dir, &file)).await?;
    app.request_restart();
    Ok(())
}

#[tauri::command]
pub async fn restore_result(state: State<'_, AppState>) -> CmdResult<Option<restore::RestoreResult>> {
    Ok(restore::last_result(&data_dir(&state)?))
}

#[tauri::command]
pub async fn dismiss_restore_result(state: State<'_, AppState>) -> CmdResult<()> {
    restore::forget_result(&data_dir(&state)?).map_err(err)
}

#[tauri::command]
pub async fn open_backups_folder(state: State<'_, AppState>) -> CmdResult<()> {
    let dir = restore::backups_dir(&data_dir(&state)?);
    std::fs::create_dir_all(&dir).map_err(err)?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(err)?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(&dir).spawn().map_err(err)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_message_after_the_restart_says_what_happened_to_todays_data() {
        let mut r = restore::RestoreResult { ok: true, file: "b.sqlite".into(), created_at: None, at: String::new(), safety_backup: None, error: None };
        assert!(toast(&r).1.contains("נשמרו בתיקיית הגיבויים"));
        r.ok = false;
        r.error = Some("הקובץ פגום.".into());
        let (t, b) = toast(&r);
        assert!(t.contains("לא בוצע") && b.contains("נשארו כמו שהיו") && b.contains("הקובץ פגום."));
    }

    #[tokio::test]
    async fn a_second_request_is_told_to_wait() {
        let (tx, rx) = std::sync::mpsc::channel::<()>();
        let (up, is_up) = tokio::sync::oneshot::channel();
        let first = tokio::spawn(off_thread(move || {
            up.send(()).ok();
            rx.recv().ok();
            Ok(1)
        }));
        is_up.await.unwrap();
        assert!(off_thread(|| Ok(2)).await.unwrap_err().contains("להמתין"));
        tx.send(()).unwrap();
        assert_eq!(first.await.unwrap(), Ok(1));
        assert_eq!(off_thread(|| Ok(3)).await, Ok(3));
    }
}
