//! ChatGPT desktop app, "Chat" mode. Unlike Work mode it writes no session file; the only local
//! trace is a row per conversation in `<codex home>/sqlite/codex.db`, table `local_thread_catalog`
//! (`thread_id`, `display_title`, `source_kind` = 'chatgpt', `source_created_at`,
//! `source_updated_at` in Unix seconds). Seen on the owner's PC 2026-12-18 (app 26.1212); not
//! documented by OpenAI. No model, no tokens: activity is counted with unknown tokens, never 0.
//!
//! Read-only (SQLite read-only + query_only, the WAL is honoured). Only the id, title, times and the
//! account id inside `host_id` (`chatgpt:<account id>:<user id>`, seen on the client's PC
//! 2026-12-21; the same id Codex session files carry as `creator_account_id`) are read; the typed
//! prompt history the app keeps elsewhere is never opened.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "chatgpt_desktop_catalog";
/// Updates closer together than this are one exchange (the app retitles a chat a few seconds
/// after the first message).
const SAME_EXCHANGE_SECS: f64 = 20.0;

#[derive(Debug, Default)]
pub struct ScanState {
    /// thread id -> (last counted update time, last title sent)
    seen: HashMap<String, (f64, Option<String>)>,
}

pub fn db_path() -> Option<PathBuf> {
    crate::codex_logs::sessions_dir().and_then(|s| s.parent().map(|h| h.join("sqlite").join("codex.db")))
}

/// `chatgpt:<account id>:<user id>` → the account id, so chat rows join the same subscription as
/// the account's Codex rows. Anything else → `None` (the row stays "no account", never guessed).
fn account_from_host(host: Option<&str>) -> Option<String> {
    let mut parts = host?.split(':');
    if parts.next()? != "chatgpt" {
        return None;
    }
    let id = parts.next()?;
    ((8..=100).contains(&id.len()) && id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')).then(|| id.to_string())
}

fn rfc3339(secs: f64) -> Option<String> {
    chrono::DateTime::from_timestamp(secs.trunc() as i64, ((secs.fract() * 1e9) as u32).min(999_999_999)).map(|d| d.to_rfc3339())
}

/// Rows updated after `since` (Unix seconds) → messages for the writer.
pub fn scan(conn: &Connection, machine: &str, since: f64, st: &mut ScanState) -> rusqlite::Result<Vec<WriterMsg>> {
    let mut stmt = conn.prepare(
        "SELECT thread_id, display_title, source_created_at, source_updated_at, host_id FROM local_thread_catalog
         WHERE source_kind = 'chatgpt' AND source_updated_at >= ?1 ORDER BY source_updated_at LIMIT 2000",
    )?;
    let rows = stmt.query_map([since], |r| Ok((r.get::<_, String>(0)?, r.get::<_, Option<String>>(1)?, r.get::<_, Option<f64>>(2)?, r.get::<_, Option<f64>>(3)?, r.get::<_, Option<String>>(4)?)))?;
    let mut out = vec![];
    for row in rows {
        let (id, title, created, updated, host) = row?;
        if id.is_empty() || id.len() > 200 || !id.chars().all(|c| c.is_ascii_alphanumeric() || c == '-') {
            continue;
        }
        let Some(updated) = updated.or(created) else { continue };
        let title = title.map(|t| t.trim().chars().filter(|c| !c.is_control()).take(120).collect::<String>()).filter(|t| !t.is_empty());
        let prev = st.seen.get(&id).cloned();
        let count = match &prev {
            None => true,
            Some((last, _)) => updated - last > SAME_EXCHANGE_SECS,
        };
        if count {
            let at = rfc3339(updated);
            out.push(WriterMsg::Observation(Box::new(Observation {
                source: SOURCE.into(),
                source_event_id: format!("{id}:{}", updated.trunc() as i64),
                provider: Some("openai".into()),
                channel: Some("desktop".into()),
                machine: Some(machine.into()),
                session_id: Some(id.clone()),
                account_id: account_from_host(host.as_deref()),
                agent: Some("ChatGPT (אפליקציה, צ'אט)".into()),
                status: Some("ok".into()),
                ended_at: at.clone(),
                event_time: at,
                is_final: true,
                ..Default::default()
            })));
        }
        if title.is_some() && prev.as_ref().map(|p| &p.1) != Some(&title) {
            out.push(WriterMsg::TranscriptMeta { session_id: id.clone(), title: title.clone(), project: None });
        }
        let last = if count { updated } else { prev.map(|p| p.0).unwrap_or(updated) };
        st.seen.insert(id, (last, title));
    }
    Ok(out)
}

fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(Duration::from_millis(500))?;
    conn.pragma_update(None, "query_only", true)?;
    Ok(conn)
}

/// Background reader: once a minute, when the catalog (or its WAL) changed, read rows of the last 8 days.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>, machine: String) {
    let _ = std::thread::Builder::new().name("geeknet-chatgpt-catalog".into()).spawn(move || {
        let mut st = ScanState::default();
        let mut last_stamp = None;
        loop {
            if let Some(path) = db_path().filter(|p| p.is_file()) {
                let m = |p: &Path| std::fs::metadata(p).ok().map(|m| (m.modified().unwrap_or(SystemTime::UNIX_EPOCH), m.len()));
                let stamp = (m(&path), m(&path.with_extension("db-wal")));
                if Some(&stamp) != last_stamp.as_ref() {
                    let since = (chrono::Utc::now() - chrono::Duration::days(8)).timestamp() as f64;
                    match open_read_only(&path).and_then(|c| scan(&c, &machine, since, &mut st)) {
                        Ok(msgs) => {
                            last_stamp = Some(stamp);
                            for msg in msgs {
                                if tx.send(msg).is_err() {
                                    return;
                                }
                            }
                        }
                        Err(e) => tracing::debug!("chatgpt catalog not read: {e}"),
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(60));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_request_per_exchange_with_name_and_unknown_tokens() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch(
            "CREATE TABLE local_thread_catalog(thread_id TEXT, display_title TEXT, source_kind TEXT, host_id TEXT, source_created_at REAL, source_updated_at REAL, cwd TEXT);
             INSERT INTO local_thread_catalog VALUES('6b25174a-9be4-83ed-b964-a9b6895dc034','GeekNet chat test','chatgpt','chatgpt:7deda411-3fec-4d2b-8c63-a939cd244b53:user-abc',1797592907.143,1797592910.751,NULL);
             INSERT INTO local_thread_catalog VALUES('w-1','Work chat','codex','x',1797592000,1797592001,'C:\\x');",
        )
        .unwrap();
        let mut st = ScanState::default();
        let out = scan(&c, "PC", 0.0, &mut st).unwrap();
        assert_eq!(out.len(), 2);
        let WriterMsg::Observation(o) = &out[0] else { panic!() };
        assert_eq!(o.source_event_id, "6b25174a-9be4-83ed-b964-a9b6895dc034:1797592910");
        assert_eq!(o.provider.as_deref(), Some("openai"));
        assert!(o.usage.input_total.is_none() && o.usage.output_total.is_none());
        assert_eq!(o.account_id.as_deref(), Some("7deda411-3fec-4d2b-8c63-a939cd244b53"));
        let WriterMsg::TranscriptMeta { title, .. } = &out[1] else { panic!() };
        assert_eq!(title.as_deref(), Some("GeekNet chat test"));
        // a retitle seconds later is the same exchange; nothing new
        c.execute("UPDATE local_thread_catalog SET source_updated_at=1797592915 WHERE source_kind='chatgpt'", []).unwrap();
        assert!(scan(&c, "PC", 0.0, &mut st).unwrap().is_empty());
        // a later message counts again
        c.execute("UPDATE local_thread_catalog SET source_updated_at=1797593000 WHERE source_kind='chatgpt'", []).unwrap();
        assert_eq!(scan(&c, "PC", 0.0, &mut st).unwrap().len(), 1);
    }

    #[test]
    fn a_replay_fills_the_account_of_a_row_stored_without_one() {
        let mut store = geeknet_core::store::Store::open_in_memory().unwrap();
        let mut o = Observation { source: SOURCE.into(), source_event_id: "t-1:1".into(), provider: Some("openai".into()), session_id: Some("t-1".into()), is_final: true, ..Default::default() };
        store.ingest(&o).unwrap();
        o.account_id = Some("acct-1".into());
        assert!(matches!(store.ingest(&o).unwrap(), geeknet_core::store::IngestOutcome::Duplicate));
        let rows = store.list_requests(&geeknet_core::store::Filter::default()).unwrap();
        assert_eq!(rows.len(), 1);
        assert_eq!(rows[0].account_id.as_deref(), Some("acct-1"));
    }

    #[test]
    fn account_only_from_a_chatgpt_host() {
        assert_eq!(account_from_host(Some("chatgpt:7deda411-3fec:user-x")).as_deref(), Some("7deda411-3fec"));
        assert_eq!(account_from_host(Some("local")), None);
        assert_eq!(account_from_host(Some("chatgpt:x")), None);
        assert_eq!(account_from_host(Some("chatgpt:bad id!:u")), None);
        assert_eq!(account_from_host(None), None);
    }
}
