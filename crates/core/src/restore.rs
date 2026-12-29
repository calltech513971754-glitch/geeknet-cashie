//! Restore a backup of the app's database.
//!
//! The database is open all the time (collector, gateway, windows), so a file is never swapped
//! under it. A restore has two steps:
//! 1. `stage`: the chosen file is copied into the data folder, and the COPY is checked (intact,
//!    this app's database, not from a newer version) and brought to this app's schema. The
//!    backup itself is never changed. Any fault ends here, with today's data untouched.
//! 2. `apply_pending`: on the next start, before anything opens the database, today's data is
//!    saved to the backups folder, the files are swapped by renaming, and the new database is
//!    opened and checked. Any fault puts today's files back. A start that finds a swap that was
//!    cut in the middle (power, crash) puts today's files back too.

use crate::store::{Store, MIGRATIONS};
use chrono::{DateTime, NaiveDateTime, Utc};
use rusqlite::{Connection, OpenFlags};
use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

const LIVE: &str = "cashier.sqlite";
const PENDING: &str = "restore-pending.sqlite";
const PLAN: &str = "restore-pending.json";
const OLD: &str = "before-restore.sqlite";
const RESULT: &str = "restore-result.json";
const STAGING: &str = "restore-staging.sqlite";
/// Tables that every version of this app's database has had since the first one.
const OWN_TABLES: [&str; 5] = ["settings", "requests", "observations", "accounts", "audit_log"];

#[derive(Debug, thiserror::Error)]
pub enum RestoreError {
    #[error("הקובץ לא נמצא בתיקיית הגיבויים. אפשר לבחור גיבוי אחר.")]
    Missing,
    #[error("הקובץ פגום ואי אפשר לשחזר ממנו. אפשר לבחור גיבוי אחר.")]
    Corrupt,
    #[error("זה לא גיבוי של GeekNet_Cashier. אפשר לבחור קובץ אחר מהרשימה.")]
    NotOurs,
    #[error("הגיבוי נוצר בגרסה חדשה יותר של האפליקציה (מבנה {found}, וכאן {app}). צריך לעדכן את האפליקציה ואז לנסות שוב.")]
    Newer { found: i64, app: i64 },
    #[error("קובצי הנתונים עדיין בשימוש. צריך לסגור את האפליקציה לגמרי (\"יציאה מלאה\" בתפריט המגש), לפתוח אותה ולנסות שוב.")]
    Busy,
    #[error("השחזור נקטע באמצע (כיבוי או קריסה). אפשר לנסות שוב.")]
    Interrupted,
    #[error("הקריאה או הכתיבה לדיסק נכשלה: {0}. כדאי לבדוק שיש מקום פנוי בדיסק ולנסות שוב.")]
    Io(#[from] std::io::Error),
    #[error("מסד הנתונים לא נפתח: {0}. אפשר לנסות שוב או לבחור גיבוי אחר.")]
    Db(String),
}

type Res<T> = std::result::Result<T, RestoreError>;

impl From<rusqlite::Error> for RestoreError {
    fn from(e: rusqlite::Error) -> Self {
        use rusqlite::ErrorCode::*;
        match e.sqlite_error_code() {
            Some(NotADatabase) => RestoreError::NotOurs,
            Some(DatabaseCorrupt) => RestoreError::Corrupt,
            Some(DatabaseBusy | DatabaseLocked) => RestoreError::Busy,
            _ => RestoreError::Db(e.to_string()),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct BackupInfo {
    pub file: String,
    /// manual | before_update | before_restore | other
    pub kind: String,
    /// When the backup was made: from its name, else the file's own time. None = not known.
    pub created_at: Option<String>,
    pub size_bytes: u64,
}

/// What is inside a database, for the question before the restore.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Contents {
    pub schema_version: i64,
    pub requests: Option<i64>,
    pub clients: Option<i64>,
    pub time_entries: Option<i64>,
    /// Time of the newest request.
    pub last_activity_at: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
struct Plan {
    file: String,
    created_at: Option<String>,
    /// Set just before the files are moved: a start that sees it was cut in the middle.
    started: bool,
    #[serde(default)]
    safety_backup: Option<String>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct RestoreResult {
    pub ok: bool,
    /// The backup that was restored, or that was asked for.
    pub file: String,
    pub created_at: Option<String>,
    pub at: String,
    /// Where the data from before the restore was saved (file name in the backups folder).
    pub safety_backup: Option<String>,
    pub error: Option<String>,
}

fn sibling(p: &Path, suffix: &str) -> PathBuf {
    let mut s = p.as_os_str().to_owned();
    s.push(suffix);
    PathBuf::from(s)
}

fn remove(p: &Path) -> std::io::Result<()> {
    match std::fs::remove_file(p) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
        _ => Ok(()),
    }
}

/// A database file with its -wal and -shm.
fn remove_db(p: &Path) -> std::io::Result<()> {
    remove(p)?;
    remove(&sibling(p, "-wal"))?;
    remove(&sibling(p, "-shm"))
}

pub fn backups_dir(data_dir: &Path) -> PathBuf {
    data_dir.join("backups")
}

fn stamp() -> String {
    Utc::now().format("%Y%m%dT%H%M%SZ").to_string()
}

/// The time written in a backup's name, e.g. cashier-20261220T101500Z.sqlite.
fn time_in_name(name: &str) -> Option<DateTime<Utc>> {
    name.split(['-', '.']).find_map(|part| NaiveDateTime::parse_from_str(part, "%Y%m%dT%H%M%SZ").ok()).map(|t| t.and_utc())
}

/// Backups in the app's folder, newest first. A file the user put there himself is listed too.
pub fn list_backups(data_dir: &Path) -> Res<Vec<BackupInfo>> {
    let rd = match std::fs::read_dir(backups_dir(data_dir)) {
        Ok(rd) => rd,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
        Err(e) => return Err(e.into()),
    };
    let mut out = vec![];
    for e in rd {
        let e = e?;
        let Some(file) = e.file_name().to_str().map(str::to_string) else { continue };
        let meta = e.metadata()?;
        // demo-*: the practice data of the demo mode, never real data
        if !meta.is_file() || !file.to_ascii_lowercase().ends_with(".sqlite") || file.starts_with("demo-") {
            continue;
        }
        let kind = if file.starts_with("cashier-before-restore-") {
            "before_restore"
        } else if file.starts_with("cashier-pre-migration-") {
            "before_update"
        } else if file.starts_with("cashier-") && time_in_name(&file).is_some() {
            "manual"
        } else {
            "other"
        };
        let at = time_in_name(&file).or_else(|| meta.modified().ok().map(DateTime::<Utc>::from));
        out.push(BackupInfo { kind: kind.into(), created_at: at.map(|t| t.to_rfc3339()), size_bytes: meta.len(), file });
    }
    out.sort_by(|a, b| b.created_at.cmp(&a.created_at).then(b.file.cmp(&a.file)));
    Ok(out)
}

/// Path of a listed backup. Only a plain file name inside the backups folder is accepted.
fn backup_path(data_dir: &Path, file: &str) -> Res<(PathBuf, BackupInfo)> {
    let info = list_backups(data_dir)?.into_iter().find(|b| b.file == file).ok_or(RestoreError::Missing)?;
    Ok((backups_dir(data_dir).join(&info.file), info))
}

fn count(c: &Connection, table: &str) -> Option<i64> {
    // an older backup may not have the table yet: not known, not 0
    c.query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |r| r.get(0)).ok()
}

fn contents(c: &Connection) -> Res<Contents> {
    Ok(Contents {
        schema_version: c.query_row("PRAGMA user_version", [], |r| r.get(0))?,
        requests: count(c, "requests"),
        clients: count(c, "clients"),
        time_entries: count(c, "time_entries"),
        last_activity_at: c.query_row("SELECT MAX(last_seen_at) FROM requests", [], |r| r.get(0)).ok().flatten(),
    })
}

/// What the app holds now.
pub fn live_contents(data_dir: &Path) -> Res<Contents> {
    contents(&Connection::open_with_flags(data_dir.join(LIVE), OpenFlags::SQLITE_OPEN_READ_WRITE)?)
}

/// Every table of the schema this file says it has is there, and nothing that runs by itself.
fn is_our_database(c: &Connection, version: i64) -> Res<bool> {
    let names = |c: &Connection, kind: &str| -> Res<std::collections::BTreeSet<String>> {
        let mut st = c.prepare("SELECT name FROM sqlite_master WHERE type=?1 AND NOT (type='table' AND substr(name,1,7)='sqlite_')")?;
        let r = st.query_map([kind], |r| r.get(0))?.collect::<std::result::Result<_, _>>()?;
        Ok(r)
    };
    if version < 1 {
        return Ok(false);
    }
    let have = names(c, "table")?;
    if !OWN_TABLES.iter().all(|t| have.contains(*t)) {
        return Ok(false);
    }
    let want = Connection::open_in_memory()?;
    for sql in &MIGRATIONS[..version as usize] {
        want.execute_batch(sql)?;
    }
    Ok(names(&want, "table")?.is_subset(&have) && names(c, "trigger")?.is_empty() && names(c, "view")?.is_empty())
}

/// Copy the backup next to the live database and check the copy. The copy is left at `STAGING`,
/// as one closed file without -wal.
fn check_copy(data_dir: &Path, source: &Path) -> Res<(PathBuf, Contents)> {
    let copy = data_dir.join(STAGING);
    remove_db(&copy)?;
    let r = (|| {
        if std::fs::metadata(source).map_err(|_| RestoreError::Missing)?.len() == 0 {
            return Err(RestoreError::Corrupt);
        }
        std::fs::copy(source, &copy)?;
        // a file that was copied by hand from a running app may come with its log beside it
        if sibling(source, "-wal").is_file() {
            std::fs::copy(sibling(source, "-wal"), sibling(&copy, "-wal"))?;
        }
        let c = Connection::open_with_flags(&copy, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        let answer: String = c.query_row("PRAGMA integrity_check", [], |r| r.get(0))?;
        if answer != "ok" {
            return Err(RestoreError::Corrupt);
        }
        let found: i64 = c.query_row("PRAGMA user_version", [], |r| r.get(0))?;
        let app = MIGRATIONS.len() as i64;
        if found > app {
            // a newer file of ours, or somebody else's database that happens to use a high number
            let tables: i64 = c.query_row("SELECT COUNT(*) FROM sqlite_master WHERE type='table' AND name IN ('settings','requests','observations','accounts','audit_log')", [], |r| r.get(0))?;
            return Err(if tables == OWN_TABLES.len() as i64 { RestoreError::Newer { found, app } } else { RestoreError::NotOurs });
        }
        if !is_our_database(&c, found)? {
            return Err(RestoreError::NotOurs);
        }
        let inside = contents(&c)?;
        c.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0))?;
        Ok(inside)
    })();
    match r {
        Ok(inside) => Ok((copy, inside)),
        Err(e) => {
            let _ = remove_db(&copy);
            Err(e)
        }
    }
}

/// Is this backup good, and what is in it? Changes nothing.
pub fn check_backup(data_dir: &Path, file: &str) -> Res<(BackupInfo, Contents)> {
    let (path, info) = backup_path(data_dir, file)?;
    let (copy, inside) = check_copy(data_dir, &path)?;
    remove_db(&copy)?;
    Ok((info, inside))
}

/// Step 1: check the backup and leave a ready copy for the next start.
pub fn stage(data_dir: &Path, file: &str) -> Res<BackupInfo> {
    let (path, info) = backup_path(data_dir, file)?;
    cancel(data_dir)?;
    let (copy, _) = check_copy(data_dir, &path)?;
    let r = (|| {
        // an older backup is brought to this app's schema now, while today's data is still in place
        drop(Store::init(Connection::open(&copy)?).map_err(|e| RestoreError::Db(e.to_string()))?);
        let c = Connection::open(&copy)?;
        c.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0))?;
        drop(c);
        std::fs::OpenOptions::new().write(true).open(&copy)?.sync_all()?;
        rename(&copy, &data_dir.join(PENDING))?;
        write_plan(data_dir, &Plan { file: info.file.clone(), created_at: info.created_at.clone(), started: false, safety_backup: None })
    })();
    if let Err(e) = r {
        let _ = remove_db(&copy);
        let _ = cancel(data_dir);
        return Err(e);
    }
    Ok(info)
}

/// Forget a staged restore that did not start.
pub fn cancel(data_dir: &Path) -> Res<()> {
    remove(&data_dir.join(PLAN))?;
    remove_db(&data_dir.join(PENDING))?;
    Ok(())
}

fn write_json<T: Serialize>(path: &Path, v: &T) -> Res<()> {
    use std::io::Write;
    let tmp = sibling(path, ".tmp");
    let mut f = std::fs::File::create(&tmp)?;
    f.write_all(serde_json::to_string(v).map_err(|e| RestoreError::Db(e.to_string()))?.as_bytes())?;
    f.sync_all()?;
    drop(f);
    std::fs::rename(&tmp, path)?;
    Ok(())
}

fn write_plan(data_dir: &Path, p: &Plan) -> Res<()> {
    write_json(&data_dir.join(PLAN), p)
}

/// Result of the last restore, until the user has seen it.
pub fn last_result(data_dir: &Path) -> Option<RestoreResult> {
    serde_json::from_str(&std::fs::read_to_string(data_dir.join(RESULT)).ok()?).ok()
}

pub fn forget_result(data_dir: &Path) -> Res<()> {
    Ok(remove(&data_dir.join(RESULT))?)
}

/// Step 2, on start, BEFORE the database is opened. Waits up to `wait` for the previous process of
/// the app to let go of the files. None = there was nothing to do.
pub fn apply_pending(data_dir: &Path, wait: Duration) -> Option<RestoreResult> {
    let plan: Option<Plan> = std::fs::read_to_string(data_dir.join(PLAN)).ok().and_then(|t| serde_json::from_str(&t).ok());
    let _ = remove_db(&data_dir.join(STAGING));
    let moved = data_dir.join(OLD).exists();
    if plan.is_none() {
        if moved && data_dir.join(LIVE).exists() {
            // left over from a restore that ended well: its data is in the backups folder
            let _ = remove_db(&data_dir.join(OLD));
        }
        if !today_is_aside(data_dir) {
            return None;
        }
    }
    let mut plan = plan.unwrap_or(Plan { file: String::new(), created_at: None, started: true, safety_backup: None });
    let outcome = if plan.started || moved {
        // cut in the middle: the new file may be in place already and only its check is missing
        if moved && data_dir.join(LIVE).exists() && !data_dir.join(PENDING).exists() {
            finish(data_dir)
        } else {
            put_back(data_dir).and(Err(RestoreError::Interrupted))
        }
    } else {
        swap(data_dir, &mut plan, wait)
    };
    let result = RestoreResult {
        ok: outcome.is_ok(),
        file: plan.file,
        created_at: plan.created_at,
        at: Utc::now().to_rfc3339(),
        safety_backup: plan.safety_backup,
        error: outcome.err().map(|e| e.to_string()),
    };
    let _ = write_json(&data_dir.join(RESULT), &result);
    if !today_is_aside(data_dir) {
        let _ = cancel(data_dir);
    }
    if result.ok {
        if let Ok(s) = Store::open(&data_dir.join(LIVE)) {
            let _ = s.audit("user", "backup_restore", &result.file, "ok", result.safety_backup.as_deref());
        }
    }
    Some(result)
}

/// Today's data stands aside and nothing is in its place. The app must not open the database then:
/// it would start a new, empty one.
pub fn today_is_aside(data_dir: &Path) -> bool {
    data_dir.join(OLD).exists() && !data_dir.join(LIVE).exists()
}

/// Rename, trying again for a while: a virus scanner may hold a new file for a moment.
fn rename(from: &Path, to: &Path) -> std::io::Result<()> {
    for _ in 0..20 {
        if std::fs::rename(from, to).is_ok() {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    std::fs::rename(from, to)
}

/// Save today's data and take the files away from it. Nothing was moved yet when this fails.
fn save_today(data_dir: &Path, wait: Duration) -> Res<String> {
    let live = data_dir.join(LIVE);
    std::fs::create_dir_all(backups_dir(data_dir))?;
    let name = (0..100)
        .map(|n| if n == 0 { format!("cashier-before-restore-{}.sqlite", stamp()) } else { format!("cashier-before-restore-{}-{n}.sqlite", stamp()) })
        .find(|n| !backups_dir(data_dir).join(n).exists())
        .ok_or(RestoreError::Busy)?;
    let dest = backups_dir(data_dir).join(&name);
    let until = Instant::now() + wait;
    let c = loop {
        let c = Connection::open_with_flags(&live, OpenFlags::SQLITE_OPEN_READ_WRITE)?;
        c.busy_timeout(Duration::from_millis(200))?;
        // leaving WAL mode works only when nobody else has the file open, and it folds the log in
        match c.query_row("PRAGMA journal_mode=DELETE", [], |r| r.get::<_, String>(0)).map_err(RestoreError::from) {
            Ok(m) if m.eq_ignore_ascii_case("delete") => break Some(c),
            Ok(_) | Err(RestoreError::Busy) if Instant::now() < until => std::thread::sleep(Duration::from_millis(100)),
            Ok(_) | Err(RestoreError::Busy) => return Err(RestoreError::Busy),
            // today's file itself is damaged: it is still kept, as it is
            Err(_) => break None,
        }
    };
    let saved = c.is_some_and(|c| c.execute("VACUUM INTO ?1", [dest.to_string_lossy().as_ref()]).is_ok());
    if !saved {
        remove(&dest)?;
        std::fs::copy(&live, &dest)?;
        if sibling(&live, "-wal").is_file() {
            std::fs::copy(sibling(&live, "-wal"), sibling(&dest, "-wal"))?;
        }
    }
    Ok(name)
}

fn swap(data_dir: &Path, plan: &mut Plan, wait: Duration) -> Res<()> {
    let (live, pending, old) = (data_dir.join(LIVE), data_dir.join(PENDING), data_dir.join(OLD));
    if !pending.is_file() {
        return Err(RestoreError::Missing);
    }
    if live.is_file() {
        plan.safety_backup = Some(save_today(data_dir, wait)?);
        plan.started = true;
        write_plan(data_dir, plan)?;
        // the main file goes first: as long as it is missing, `put_back` knows what to do
        rename(&live, &old).map_err(|_| RestoreError::Busy)?;
        for s in ["-wal", "-shm"] {
            if sibling(&live, s).exists() {
                if let Err(e) = rename(&sibling(&live, s), &sibling(&old, s)) {
                    put_back(data_dir)?;
                    return Err(e.into());
                }
            }
        }
    }
    if let Err(e) = rename(&pending, &live) {
        put_back(data_dir)?;
        return Err(e.into());
    }
    finish(data_dir)
}

/// The new file is in place: open it as the app will, and only then let go of the old one.
fn finish(data_dir: &Path) -> Res<()> {
    let live = data_dir.join(LIVE);
    let good = Store::open(&live).and_then(|s| s.integrity_ok());
    if !matches!(good, Ok(true)) {
        if data_dir.join(OLD).exists() {
            remove_db(&live)?;
            put_back(data_dir)?;
        }
        return Err(RestoreError::Corrupt);
    }
    // today's data is in the backups folder; a file that cannot be deleted now is only in the way
    let _ = remove_db(&data_dir.join(OLD));
    Ok(())
}

/// Bring today's files back to their place. Safe to repeat.
fn put_back(data_dir: &Path) -> Res<()> {
    let (live, old) = (data_dir.join(LIVE), data_dir.join(OLD));
    if !old.exists() || live.exists() {
        return Ok(());
    }
    for s in ["-wal", "-shm"] {
        if sibling(&old, s).exists() {
            rename(&sibling(&old, s), &sibling(&live, s))?;
        }
    }
    rename(&old, &live)?;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    const NOW: Duration = Duration::from_millis(300);

    struct App {
        _tmp: tempfile::TempDir,
        dir: PathBuf,
    }
    impl App {
        /// A data folder with Hebrew and a space in its name, like a Windows user folder.
        fn new() -> Self {
            let tmp = tempfile::tempdir().unwrap();
            let dir = tmp.path().join("נתוני אפליקציה");
            std::fs::create_dir_all(dir.join("backups")).unwrap();
            let a = App { _tmp: tmp, dir };
            a.set("who", "today");
            a
        }
        fn store(&self) -> Store {
            Store::open(&self.dir.join(LIVE)).unwrap()
        }
        fn set(&self, k: &str, v: &str) {
            self.store().set_setting(k, v).unwrap();
        }
        fn who(&self) -> String {
            self.store().get_setting("who").unwrap().unwrap()
        }
        fn backup(&self, name: &str) {
            self.store().backup_to(&self.dir.join("backups").join(name)).unwrap();
        }
        fn put(&self, name: &str, bytes: &[u8]) {
            std::fs::write(self.dir.join("backups").join(name), bytes).unwrap();
        }
        /// Files a restore may leave in the data folder.
        fn leftovers(&self) -> Vec<String> {
            let mut v: Vec<String> = std::fs::read_dir(&self.dir).unwrap().map(|e| e.unwrap().file_name().to_string_lossy().into_owned()).filter(|n| n.contains("restore") && n != RESULT).collect();
            v.sort();
            v
        }
        /// Refused at the first step: today's data is as it was and nothing waits for the next start.
        fn refused(&self, name: &str) -> RestoreError {
            let e = stage(&self.dir, name).unwrap_err();
            assert_eq!(check_backup(&self.dir, name).unwrap_err().to_string(), e.to_string(), "the question before the restore says the same");
            assert!(apply_pending(&self.dir, NOW).is_none());
            assert_eq!(self.who(), "today");
            assert!(self.leftovers().is_empty(), "{:?}", self.leftovers());
            e
        }
    }

    #[test]
    fn backup_change_restore_brings_the_old_data_and_keeps_todays_in_a_backup() {
        let a = App::new();
        a.set("who", "yesterday");
        a.store().add_client("לקוח", "client", None, None).unwrap();
        a.backup("cashier-20261201T080000Z.sqlite");
        a.set("who", "today");
        a.store().add_client("עוד לקוח", "client", None, None).unwrap();

        let (info, inside) = check_backup(&a.dir, "cashier-20261201T080000Z.sqlite").unwrap();
        assert_eq!((info.kind.as_str(), info.created_at.as_deref()), ("manual", Some("2026-12-01T08:00:00+00:00")));
        assert_eq!((inside.clients, inside.requests, inside.last_activity_at), (Some(1), Some(0), None));
        assert_eq!(live_contents(&a.dir).unwrap().clients, Some(2));

        stage(&a.dir, "cashier-20261201T080000Z.sqlite").unwrap();
        // the app goes on writing until it restarts: this must be in the safety backup too
        a.set("late", "yes");
        assert_eq!(a.who(), "today", "nothing changes before the restart");

        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(a.who(), "yesterday");
        assert_eq!(a.store().list_clients(true).unwrap().len(), 1);
        assert!(a.store().integrity_ok().unwrap());
        assert!(a.store().audit_log(10).unwrap().iter().any(|x| x.action == "backup_restore"));
        assert_eq!(last_result(&a.dir), Some(r.clone()));
        assert!(a.leftovers().is_empty(), "{:?}", a.leftovers());
        assert!(apply_pending(&a.dir, NOW).is_none(), "only once");
        forget_result(&a.dir).unwrap();
        assert_eq!(last_result(&a.dir), None);

        // and back again, from the backup that was made on the way
        let saved = r.safety_backup.unwrap();
        let row = list_backups(&a.dir).unwrap().into_iter().find(|b| b.file == saved).unwrap();
        assert_eq!(row.kind, "before_restore");
        stage(&a.dir, &saved).unwrap();
        assert!(apply_pending(&a.dir, NOW).unwrap().ok);
        assert_eq!((a.who().as_str(), a.store().get_setting("late").unwrap().as_deref()), ("today", Some("yes")));
        assert_eq!(a.store().list_clients(true).unwrap().len(), 2);
    }

    #[test]
    fn data_that_is_only_in_the_log_file_is_saved_before_the_swap() {
        let a = App::new();
        a.backup("cashier-20261201T080000Z.sqlite");
        stage(&a.dir, "cashier-20261201T080000Z.sqlite").unwrap();
        // a process that died with committed rows still in -wal
        let copy = a._tmp.path().join("crashed");
        std::fs::create_dir_all(&copy).unwrap();
        let s = a.store();
        s.set_setting("who", "in the log").unwrap();
        for f in [LIVE.to_string(), format!("{LIVE}-wal")] {
            std::fs::copy(a.dir.join(&f), copy.join(&f)).unwrap();
        }
        drop(s);
        remove_db(&a.dir.join(LIVE)).unwrap();
        for f in [LIVE.to_string(), format!("{LIVE}-wal")] {
            std::fs::copy(copy.join(&f), a.dir.join(&f)).unwrap();
        }
        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(r.ok, "{:?}", r.error);
        let saved = Store::open(&a.dir.join("backups").join(r.safety_backup.unwrap())).unwrap();
        assert_eq!(saved.get_setting("who").unwrap().as_deref(), Some("in the log"));
    }

    #[test]
    fn every_older_schema_is_brought_to_this_version_and_the_backup_file_is_not_touched() {
        for v in 1..MIGRATIONS.len() {
            let a = App::new();
            let name = format!("cashier-pre-migration-v{v}-20261101T080000Z-abcd1234.sqlite");
            let path = a.dir.join("backups").join(&name);
            {
                let c = Connection::open(&path).unwrap();
                for sql in &MIGRATIONS[..v] {
                    c.execute_batch(sql).unwrap();
                }
                c.pragma_update(None, "user_version", v as i64).unwrap();
                c.execute("INSERT INTO settings(key,value) VALUES('who','old version')", []).unwrap();
            }
            let before = std::fs::read(&path).unwrap();
            let (info, inside) = check_backup(&a.dir, &name).unwrap();
            assert_eq!((info.kind.as_str(), inside.schema_version), ("before_update", v as i64));
            stage(&a.dir, &name).unwrap();
            let r = apply_pending(&a.dir, NOW).unwrap();
            assert!(r.ok, "v{v}: {:?}", r.error);
            assert_eq!((a.who().as_str(), a.store().schema_version().unwrap()), ("old version", MIGRATIONS.len() as i64));
            assert_eq!(std::fs::read(&path).unwrap(), before, "v{v}");
        }
    }

    #[test]
    fn a_backup_from_before_clients_existed_says_unknown_and_not_zero() {
        let a = App::new();
        let c = Connection::open(a.dir.join("backups/old.sqlite")).unwrap();
        c.execute_batch(MIGRATIONS[0]).unwrap();
        c.pragma_update(None, "user_version", 1).unwrap();
        drop(c);
        let (info, inside) = check_backup(&a.dir, "old.sqlite").unwrap();
        assert_eq!((info.kind.as_str(), inside.clients, inside.time_entries), ("other", None, None));
    }

    #[test]
    fn damaged_files_are_refused() {
        let a = App::new();
        for i in 0..300 {
            a.set(&format!("k{i}"), &"x".repeat(400));
        }
        a.backup("good.sqlite");
        let good = std::fs::read(a.dir.join("backups/good.sqlite")).unwrap();
        // pages overwritten in the middle, the header is fine
        let mut bad = good.clone();
        let n = bad.len();
        bad[n / 2..n / 2 + 20_000.min(n / 3)].fill(0xAB);
        a.put("middle.sqlite", &bad);
        a.put("cut.sqlite", &good[..n / 2]);
        a.put("empty.sqlite", b"");
        for f in ["middle.sqlite", "cut.sqlite", "empty.sqlite"] {
            assert!(matches!(a.refused(f), RestoreError::Corrupt), "{f}");
        }
    }

    #[test]
    fn files_that_are_not_this_apps_database_are_refused() {
        let a = App::new();
        a.put("text.sqlite", "זה קובץ טקסט ולא מסד נתונים. ".repeat(200).as_bytes());
        for (name, sql, version) in [
            ("other.sqlite", "CREATE TABLE notes(id INTEGER); CREATE TABLE settings(key TEXT, value TEXT);", 3),
            ("blank.sqlite", "CREATE TABLE x(id INTEGER); DROP TABLE x;", 0),
            ("other-high.sqlite", "CREATE TABLE notes(id INTEGER);", 5000),
        ] {
            let c = Connection::open(a.dir.join("backups").join(name)).unwrap();
            c.execute_batch(sql).unwrap();
            c.pragma_update(None, "user_version", version).unwrap();
        }
        // ours, with something added that would run by itself
        a.backup("trigger.sqlite");
        Connection::open(a.dir.join("backups/trigger.sqlite")).unwrap().execute_batch("CREATE TRIGGER sqliteX AFTER INSERT ON settings BEGIN DELETE FROM clients; END;").unwrap();
        for f in ["text.sqlite", "other.sqlite", "blank.sqlite", "other-high.sqlite", "trigger.sqlite"] {
            assert!(matches!(a.refused(f), RestoreError::NotOurs), "{f}");
        }
    }

    #[test]
    fn a_backup_of_a_newer_version_is_refused_with_what_to_do() {
        let a = App::new();
        a.backup("newer.sqlite");
        let c = Connection::open(a.dir.join("backups/newer.sqlite")).unwrap();
        c.pragma_update(None, "user_version", MIGRATIONS.len() as i64 + 1).unwrap();
        drop(c);
        let e = a.refused("newer.sqlite");
        assert!(matches!(e, RestoreError::Newer { .. }));
        assert!(e.to_string().contains("עדכן את האפליקציה"), "{e}");
    }

    #[test]
    fn only_files_of_the_backups_folder_can_be_chosen() {
        let a = App::new();
        a.backup("demo-20261201T080000Z.sqlite");
        for f in ["../cashier.sqlite", "/etc/passwd", "", "none.sqlite", "demo-20261201T080000Z.sqlite"] {
            assert!(matches!(a.refused(f), RestoreError::Missing), "{f}");
        }
        assert!(list_backups(&a.dir).unwrap().is_empty());
    }

    #[test]
    fn files_still_held_by_another_process_leave_todays_data() {
        let a = App::new();
        a.backup("cashier-20261201T080000Z.sqlite");
        a.set("after", "1");
        stage(&a.dir, "cashier-20261201T080000Z.sqlite").unwrap();
        let held = a.store();
        held.get_setting("who").unwrap();
        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(!r.ok);
        assert!(r.error.unwrap().contains("בשימוש"));
        assert_eq!(held.get_setting("after").unwrap().as_deref(), Some("1"));
        assert!(a.leftovers().is_empty(), "{:?}", a.leftovers());
        // it lets go a moment later: the restore waits for it
        stage(&a.dir, "cashier-20261201T080000Z.sqlite").unwrap();
        let t = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(400));
            drop(held);
        });
        let r = apply_pending(&a.dir, Duration::from_secs(10)).unwrap();
        t.join().unwrap();
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(a.store().get_setting("after").unwrap(), None);
    }

    #[test]
    fn a_copy_that_went_bad_before_the_restart_puts_todays_data_back() {
        let a = App::new();
        a.backup("b.sqlite");
        stage(&a.dir, "b.sqlite").unwrap();
        std::fs::write(a.dir.join(PENDING), b"not a database at all").unwrap();
        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(!r.ok && r.error.is_some() && r.safety_backup.is_some());
        assert_eq!(a.who(), "today");
        assert!(a.leftovers().is_empty(), "{:?}", a.leftovers());

        stage(&a.dir, "b.sqlite").unwrap();
        std::fs::remove_file(a.dir.join(PENDING)).unwrap();
        assert!(!apply_pending(&a.dir, NOW).unwrap().ok);
        assert_eq!(a.who(), "today");
    }

    /// The power goes off at every point of the swap.
    #[test]
    fn a_swap_cut_in_the_middle_never_loses_todays_data() {
        let started = |a: &App| write_plan(&a.dir, &Plan { file: "b.sqlite".into(), created_at: None, started: true, safety_backup: None }).unwrap();
        let ready = || {
            let a = App::new();
            a.set("who", "yesterday");
            a.backup("b.sqlite");
            a.set("who", "today");
            stage(&a.dir, "b.sqlite").unwrap();
            started(&a);
            a
        };
        // before any file moved
        let a = ready();
        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(!r.ok && r.error.unwrap().contains("נקטע"));
        assert_eq!(a.who(), "today");
        assert!(a.leftovers().is_empty());
        // today's file stands aside, the new one is not there yet
        let a = ready();
        std::fs::rename(a.dir.join(LIVE), a.dir.join(OLD)).unwrap();
        assert!(today_is_aside(&a.dir));
        assert!(!apply_pending(&a.dir, NOW).unwrap().ok);
        assert!(!today_is_aside(&a.dir));
        assert_eq!(a.who(), "today");
        assert!(a.leftovers().is_empty());
        // the new file is in place, only its check is missing
        let a = ready();
        std::fs::rename(a.dir.join(LIVE), a.dir.join(OLD)).unwrap();
        std::fs::rename(a.dir.join(PENDING), a.dir.join(LIVE)).unwrap();
        assert!(apply_pending(&a.dir, NOW).unwrap().ok);
        assert_eq!(a.who(), "yesterday");
        assert!(a.leftovers().is_empty());
        // the same, and the new file is bad
        let a = ready();
        std::fs::rename(a.dir.join(LIVE), a.dir.join(OLD)).unwrap();
        std::fs::remove_file(a.dir.join(PENDING)).unwrap();
        std::fs::write(a.dir.join(LIVE), b"half a file").unwrap();
        assert!(!apply_pending(&a.dir, NOW).unwrap().ok);
        assert_eq!(a.who(), "today");
        // an old file that could not be deleted after a good restore is not a new restore
        let a = App::new();
        std::fs::write(a.dir.join(OLD), b"old").unwrap();
        assert!(apply_pending(&a.dir, NOW).is_none());
        assert_eq!(a.who(), "today");
        assert!(a.leftovers().is_empty());
    }

    #[test]
    fn a_damaged_database_of_today_is_kept_as_it_is_and_can_be_replaced() {
        let a = App::new();
        a.backup("b.sqlite");
        stage(&a.dir, "b.sqlite").unwrap();
        remove_db(&a.dir.join(LIVE)).unwrap();
        std::fs::write(a.dir.join(LIVE), b"damaged beyond reading").unwrap();
        let r = apply_pending(&a.dir, NOW).unwrap();
        assert!(r.ok, "{:?}", r.error);
        assert_eq!(std::fs::read(a.dir.join("backups").join(r.safety_backup.unwrap())).unwrap(), b"damaged beyond reading");
        assert_eq!(a.who(), "today");
    }

    #[test]
    fn the_list_is_newest_first_with_kind_and_size() {
        let a = App::new();
        for n in ["cashier-20261201T080000Z.sqlite", "cashier-pre-migration-v8-20261225T080000Z-0a1b2c3d.sqlite", "cashier-20261210T080000Z.sqlite"] {
            a.backup(n);
        }
        a.put("notes.txt", b"x");
        let l = list_backups(&a.dir).unwrap();
        assert_eq!(l.iter().map(|b| b.kind.as_str()).collect::<Vec<_>>(), ["before_update", "manual", "manual"]);
        assert!(l[1].file.contains("20261210") && l.iter().all(|b| b.size_bytes > 0));
        assert!(list_backups(&a.dir.join("nothing here")).unwrap().is_empty());
    }
}
