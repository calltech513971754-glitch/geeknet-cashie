//! Grok Build desktop app (Windows): count sent messages from the app's own local state, read-only.
//!
//! The desktop app is built on the Cursor editor and has no telemetry export (checked on a real
//! install, 2026-12-13: no `~/.grok`, no OTEL settings). It keeps each chat message as a JSON row
//! `bubbleId:<conversation>:<message>` in `%APPDATA%\Cursor\User\globalStorage\state.vscdb`
//! (SQLite, table `cursorDiskKV`); reply rows have a fourth key part. We open that file read-only and let SQLite extract five fields:
//! message type, creation time, model name and the two token counters. Message text, sign-in data
//! and every other key are never selected. The format is undocumented and was seen on ONE
//! conversation (free plan, token counters 0), so this is UNVERIFIED beyond that sample: a sent
//! message is one request with unknown tokens; a reply row is added only when it carries real
//! (non-zero) token counts. Nothing is written to the app's files.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use geeknet_core::usage::NormalizedUsage;
use rusqlite::{Connection, OpenFlags};
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "grok_desktop_local";

pub fn default_db_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|a| !a.is_empty())?;
    Some(PathBuf::from(appdata).join("Cursor").join("User").join("globalStorage").join("state.vscdb"))
}

/// The desktop app was used on this PC (its state file exists).
pub fn present() -> bool {
    default_db_path().is_some_and(|p| p.is_file())
}

pub(crate) fn provider_of(model: &str) -> Option<&'static str> {
    let m = model.to_ascii_lowercase();
    if m.contains("grok") {
        Some("xai")
    } else if m.contains("claude") {
        Some("anthropic")
    } else if m.contains("gemini") {
        Some("google")
    } else if m.starts_with("gpt") || m.starts_with("o1") || m.starts_with("o3") || m.starts_with("o4") || m.contains("codex") {
        Some("openai")
    } else {
        None
    }
}

/// `createdAt` is an ISO string or epoch milliseconds.
fn time_of(v: rusqlite::types::Value) -> Option<String> {
    use rusqlite::types::Value as V;
    let ms = match v {
        V::Text(s) => return chrono::DateTime::parse_from_rfc3339(&s).ok().map(|d| d.to_utc().to_rfc3339()).or_else(|| s.parse::<i64>().ok().and_then(from_ms)),
        V::Integer(i) => i,
        V::Real(f) => f as i64,
        _ => return None,
    };
    from_ms(ms)
}

fn from_ms(ms: i64) -> Option<String> {
    // seconds are accepted too (values before year 2001 in ms terms)
    let ms = if ms < 100_000_000_000 { ms.checked_mul(1000)? } else { ms };
    chrono::DateTime::from_timestamp_millis(ms).map(|d| d.to_rfc3339())
}

/// What earlier scans already did, kept in memory. The app updates rows in place, deletes them and
/// vacuums its file, so row numbers are not a safe cursor: every scan reads the recent messages
/// again and this state decides what is new. (The store also drops repeated ids.)
#[derive(Default)]
pub struct ScanState {
    sent: HashSet<String>,
    /// Reply rows with token counts seen once: sent when the same counts are seen again, so a
    /// count that is still growing is never frozen in the store.
    pending: HashMap<String, (i64, i64)>,
    models: HashMap<String, String>,
}

/// Read the message rows created at or after `not_before` and return the ones not sent yet.
pub fn scan(conn: &Connection, machine: &str, not_before: &str, st: &mut ScanState) -> rusqlite::Result<Vec<Observation>> {
    // The key range uses the table's unique index on `key`; `;` is the character after `:`.
    let mut stmt = conn.prepare(
        "SELECT key,
                json_extract(CAST(value AS TEXT), '$.type'),
                json_extract(CAST(value AS TEXT), '$.createdAt'),
                json_extract(CAST(value AS TEXT), '$.modelInfo.modelName'),
                json_extract(CAST(value AS TEXT), '$.tokenCount.inputTokens'),
                json_extract(CAST(value AS TEXT), '$.tokenCount.outputTokens')
         FROM cursorDiskKV
         WHERE key >= 'bubbleId:' AND key < 'bubbleId;' AND json_valid(CAST(value AS TEXT))
         ORDER BY json_extract(CAST(value AS TEXT), '$.createdAt')",
    )?;
    let mut out = vec![];
    let mut still_pending = HashMap::new();
    let mut rows = stmt.query(())?;
    while let Some(r) = rows.next()? {
        let key: String = r.get(0)?;
        let kind: Option<i64> = r.get(1).unwrap_or(None);
        let time = time_of(r.get(2)?);
        let model: Option<String> = r.get::<_, Option<String>>(3).unwrap_or(None).filter(|m| !m.is_empty() && m.len() <= 120);
        let input: i64 = r.get::<_, Option<i64>>(4).unwrap_or(None).unwrap_or(0).max(0);
        let output: i64 = r.get::<_, Option<i64>>(5).unwrap_or(None).unwrap_or(0).max(0);
        // bubbleId:<conversation>:<message>[:...]
        let Some(conversation) = key.split(':').nth(1).filter(|c| !c.is_empty()).map(str::to_string) else { continue };
        let conversation = conversation.as_str();
        if key.len() > 200 {
            continue;
        }
        if let Some(m) = &model {
            st.models.insert(conversation.to_string(), m.clone());
        }
        let has_tokens = input > 0 || output > 0;
        // 1 = the user's message (one request); 2 = a reply, kept only with real token counts
        if !(kind == Some(1) || (kind == Some(2) && has_tokens)) {
            continue;
        }
        let Some(time) = time else { continue };
        if time.as_str() < not_before || st.sent.contains(&key) {
            continue;
        }
        if kind == Some(2) && st.pending.get(&key) != Some(&(input, output)) {
            still_pending.insert(key, (input, output));
            continue;
        }
        let model = model.or_else(|| st.models.get(conversation).cloned());
        // The same file serves the plain Cursor editor: only a recognised model name sets the provider.
        let provider = model.as_deref().and_then(provider_of);
        st.sent.insert(key.clone());
        out.push(Observation {
            source: SOURCE.into(),
            source_event_id: key,
            provider: provider.map(str::to_string),
            provider_request_id: None,
            correlation_id: None,
            channel: Some("desktop".into()),
            machine: Some(machine.to_string()),
            os_user: None,
            account_id: None,
            project: None,
            session_id: Some(conversation.to_string()),
            agent: Some(if provider == Some("xai") { "Grok Build (app)" } else { "Grok Build / Cursor (app)" }.into()),
            parent_agent: None,
            pid: None,
            model_requested: None,
            model_reported: model,
            model_displayed: None,
            started_at: None,
            ended_at: Some(time.clone()),
            latency_ms: None,
            status: Some("ok".into()),
            // 0 in the app's file means "not recorded", never a real zero
            usage: if has_tokens {
                NormalizedUsage { input_total: (input > 0).then_some(input as u64), output_total: (output > 0).then_some(output as u64), ..Default::default() }
            } else {
                NormalizedUsage::default()
            },
            raw_usage: None,
            source_cost_usd: None,
            destination_host: None,
            event_time: Some(time),
            is_final: true,
            demo: false,
        });
    }
    st.pending = still_pending;
    Ok(out)
}

fn open_read_only(path: &Path) -> rusqlite::Result<Connection> {
    let conn = Connection::open_with_flags(path, OpenFlags::SQLITE_OPEN_READ_ONLY | OpenFlags::SQLITE_OPEN_NO_MUTEX)?;
    conn.busy_timeout(Duration::from_millis(500))?;
    conn.pragma_update(None, "query_only", true)?;
    Ok(conn)
}

fn stamp(path: &Path) -> Option<(SystemTime, SystemTime)> {
    let m = |p: &Path| std::fs::metadata(p).and_then(|m| m.modified()).unwrap_or(SystemTime::UNIX_EPOCH);
    path.is_file().then(|| (m(path), m(&path.with_extension("vscdb-wal"))))
}

/// Background reader: once a minute, when the app's state file changed, read the recent message rows.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>, machine: String) {
    let _ = std::thread::Builder::new().name("geeknet-grok-desktop".into()).spawn(move || {
        let mut last_stamp = None;
        let mut st = ScanState::default();
        loop {
            if let Some(path) = default_db_path() {
                let now_stamp = stamp(&path);
                // a reply waiting for its second look is read again even when the file did not change
                if now_stamp.is_some() && (now_stamp != last_stamp || !st.pending.is_empty()) {
                    let not_before = (chrono::Utc::now() - chrono::Duration::days(8)).to_rfc3339();
                    match open_read_only(&path).and_then(|c| scan(&c, &machine, &not_before, &mut st)) {
                        Ok(obs) => {
                            last_stamp = now_stamp;
                            for o in obs {
                                if tx.send(WriterMsg::Observation(Box::new(o))).is_err() {
                                    return;
                                }
                            }
                        }
                        // locked or changed format: try again next minute, never touch the file
                        Err(e) => tracing::debug!("grok desktop state not read: {e}"),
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

    fn db() -> Connection {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE cursorDiskKV (key TEXT UNIQUE ON CONFLICT REPLACE, value BLOB);").unwrap();
        c
    }
    fn put(c: &Connection, key: &str, json: &str) {
        c.execute("INSERT INTO cursorDiskKV (key, value) VALUES (?1, ?2)", (key, json.as_bytes())).unwrap();
    }

    const OLD: &str = "2026-12-06T00:00:00+00:00";

    #[test]
    fn counts_sent_messages_and_reads_nothing_private() {
        let c = db();
        put(&c, "bubbleId:conv-1:b1", r#"{"type":1,"createdAt":"2026-12-13T12:00:00.000Z","text":"SECRET PROMPT","tokenCount":{"inputTokens":0,"outputTokens":0},"modelInfo":{"modelName":"grok-4.7"}}"#);
        put(&c, "bubbleId:conv-1:b2:x", r#"{"type":2,"createdAt":"2026-12-13T12:00:03.000Z","text":"SECRET ANSWER","tokenCount":{"inputTokens":0,"outputTokens":0}}"#);
        put(&c, "composerData:conv-1", r#"{"contextTokensUsed":23041,"usageData":{}}"#);
        put(&c, "cursorAuth/accessToken", "SECRET TOKEN");
        put(&c, "bubbleId:conv-2:b1", "not json");
        put(&c, "bubbleId:conv-3:old", r#"{"type":1,"createdAt":"2026-11-01T00:00:00Z","modelInfo":{"modelName":"claude-fable-5"}}"#);
        put(&c, "bubbleId:conv-4:b1", r#"{"type":1,"createdAt":"2026-12-13T12:30:00Z","modelInfo":{"modelName":"default"}}"#);
        let mut st = ScanState::default();
        let obs = scan(&c, "pc", OLD, &mut st).unwrap();
        assert_eq!(obs.len(), 2);
        let msg = &obs[0];
        assert_eq!(msg.source, SOURCE);
        assert_eq!(msg.source_event_id, "bubbleId:conv-1:b1");
        assert_eq!(msg.provider.as_deref(), Some("xai"));
        assert_eq!(msg.agent.as_deref(), Some("Grok Build (app)"));
        assert_eq!(msg.model_reported.as_deref(), Some("grok-4.7"));
        assert_eq!(msg.session_id.as_deref(), Some("conv-1"));
        assert!(msg.usage.is_empty(), "0 in the file is unknown, not zero");
        // an unrecognised model is not claimed for Grok
        assert_eq!(obs[1].provider, None);
        assert_eq!(obs[1].model_reported.as_deref(), Some("default"));
        assert!(!format!("{obs:?}").contains("SECRET"));
        // nothing new: nothing returned
        assert!(scan(&c, "pc", OLD, &mut st).unwrap().is_empty());
    }

    #[test]
    fn rows_updated_in_place_and_row_numbers_reused_are_still_counted() {
        let c = db();
        let mut st = ScanState::default();
        put(&c, "bubbleId:conv-1:b1", r#"{"type":1,"modelInfo":{"modelName":"grok-4.7"}}"#); // no time yet
        put(&c, "bubbleId:conv-1:b2:x", r#"{"type":2,"createdAt":"2026-12-13T12:00:03Z","tokenCount":{"inputTokens":0,"outputTokens":0}}"#);
        assert!(scan(&c, "pc", OLD, &mut st).unwrap().is_empty());
        // same rows, filled in later without a new row number
        c.execute("UPDATE cursorDiskKV SET value = ?1 WHERE key = 'bubbleId:conv-1:b1'", [r#"{"type":1,"createdAt":"2026-12-13T12:00:00Z","modelInfo":{"modelName":"grok-4.7"}}"#]).unwrap();
        c.execute("UPDATE cursorDiskKV SET value = ?1 WHERE key = 'bubbleId:conv-1:b2:x'", [r#"{"type":2,"createdAt":"2026-12-13T12:00:03Z","tokenCount":{"inputTokens":700,"outputTokens":10}}"#]).unwrap();
        let obs = scan(&c, "pc", OLD, &mut st).unwrap();
        assert_eq!(obs.len(), 1, "the message; the reply's counts were seen only once");
        assert_eq!(obs[0].source_event_id, "bubbleId:conv-1:b1");
        // the count is still growing: wait again
        c.execute("UPDATE cursorDiskKV SET value = ?1 WHERE key = 'bubbleId:conv-1:b2:x'", [r#"{"type":2,"createdAt":"2026-12-13T12:00:03Z","tokenCount":{"inputTokens":1200,"outputTokens":80}}"#]).unwrap();
        assert!(scan(&c, "pc", OLD, &mut st).unwrap().is_empty());
        let obs = scan(&c, "pc", OLD, &mut st).unwrap();
        assert_eq!(obs.len(), 1);
        assert_eq!((obs[0].usage.input_total, obs[0].usage.output_total), (Some(1200), Some(80)));
        assert_eq!(obs[0].model_reported.as_deref(), Some("grok-4.7"), "model of the conversation");
        assert!(scan(&c, "pc", OLD, &mut st).unwrap().is_empty());
        // the newest rows are deleted and a new message reuses a low row number
        c.execute("DELETE FROM cursorDiskKV", []).unwrap();
        put(&c, "bubbleId:conv-9:b1", r#"{"type":1,"createdAt":"2026-12-13T13:00:00Z","modelInfo":{"modelName":"claude-fable-5"}}"#);
        let obs = scan(&c, "pc", OLD, &mut st).unwrap();
        assert_eq!(obs.len(), 1);
        assert_eq!(obs[0].provider.as_deref(), Some("anthropic"));
        assert_eq!(obs[0].agent.as_deref(), Some("Grok Build / Cursor (app)"));
    }

    #[test]
    fn another_layout_is_an_error_not_a_guess() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE ItemTable (key TEXT, value BLOB);").unwrap();
        assert!(scan(&c, "pc", OLD, &mut ScanState::default()).is_err());
    }
}
