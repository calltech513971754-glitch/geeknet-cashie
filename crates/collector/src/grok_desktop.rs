//! Grok Build desktop app (Windows): count sent messages from the app's own local state, read-only.
//!
//! The desktop app is built on the Cursor editor and has no telemetry export (checked on a real
//! install, 2026-12-13: no `~/.grok`, no OTEL settings). It keeps each chat message as a JSON row
//! `bubbleId:<conversation>:<message>` in `%APPDATA%\Cursor\User\globalStorage\state.vscdb`
//! (SQLite, table `cursorDiskKV`). We open that file read-only and let SQLite extract five fields:
//! message type, creation time, model name and the two token counters. Message text, sign-in data
//! and every other key are never selected. The format is undocumented and was seen on ONE
//! conversation (free plan, token counters 0), so this is UNVERIFIED beyond that sample: a sent
//! message is one request with unknown tokens; a reply row is added only when it carries real
//! (non-zero) token counts. Nothing is written to the app's files.

use crate::WriterMsg;
use geeknet_core::model::Observation;
use geeknet_core::usage::NormalizedUsage;
use rusqlite::{Connection, OpenFlags};
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::{Duration, SystemTime};

pub const SOURCE: &str = "grok_desktop_local";
const BATCH: i64 = 2000;

pub fn default_db_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|a| !a.is_empty())?;
    Some(PathBuf::from(appdata).join("Cursor").join("User").join("globalStorage").join("state.vscdb"))
}

/// The desktop app was used on this PC (its state file exists).
pub fn present() -> bool {
    default_db_path().is_some_and(|p| p.is_file())
}

fn provider_of(model: &str) -> Option<&'static str> {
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

pub struct Scan {
    pub observations: Vec<Observation>,
    pub last_rowid: i64,
}

/// Read message rows after `after_rowid`. `not_before` drops old messages (first scan).
pub fn scan(conn: &Connection, after_rowid: i64, machine: &str, not_before: Option<&str>, models: &mut HashMap<String, String>) -> rusqlite::Result<Scan> {
    let mut stmt = conn.prepare(
        "SELECT rowid, key,
                json_extract(CAST(value AS TEXT), '$.type'),
                json_extract(CAST(value AS TEXT), '$.createdAt'),
                json_extract(CAST(value AS TEXT), '$.modelInfo.modelName'),
                json_extract(CAST(value AS TEXT), '$.tokenCount.inputTokens'),
                json_extract(CAST(value AS TEXT), '$.tokenCount.outputTokens')
         FROM cursorDiskKV
         WHERE rowid > ?1 AND substr(key, 1, 9) = 'bubbleId:' AND json_valid(CAST(value AS TEXT))
         ORDER BY rowid LIMIT ?2",
    )?;
    let mut out = Scan { observations: vec![], last_rowid: after_rowid };
    loop {
        let mut n = 0;
        let mut rows = stmt.query((out.last_rowid, BATCH))?;
        while let Some(r) = rows.next()? {
            n += 1;
            out.last_rowid = r.get(0)?;
            let key: String = r.get(1)?;
            let kind: Option<i64> = r.get(2).unwrap_or(None);
            let time = time_of(r.get(3)?);
            let model: Option<String> = r.get::<_, Option<String>>(4).unwrap_or(None).filter(|m| !m.is_empty() && m.len() <= 120);
            let input: Option<i64> = r.get(5).unwrap_or(None);
            let output: Option<i64> = r.get(6).unwrap_or(None);
            let mut parts = key.splitn(3, ':');
            let (Some(_), Some(conversation), Some(_)) = (parts.next(), parts.next(), parts.next()) else { continue };
            if key.len() > 200 {
                continue;
            }
            if let Some(m) = &model {
                models.insert(conversation.to_string(), m.clone());
            }
            let has_tokens = input.unwrap_or(0) > 0 || output.unwrap_or(0) > 0;
            // 1 = the user's message (one request); 2 = a reply, kept only with real token counts
            if !(kind == Some(1) || (kind == Some(2) && has_tokens)) {
                continue;
            }
            let Some(time) = time else { continue };
            if not_before.is_some_and(|nb| time.as_str() < nb) {
                continue;
            }
            let model = model.or_else(|| models.get(conversation).cloned());
            out.observations.push(Observation {
                source: SOURCE.into(),
                source_event_id: key.clone(),
                provider: Some(model.as_deref().and_then(provider_of).unwrap_or("xai").into()),
                provider_request_id: None,
                correlation_id: None,
                channel: Some("desktop".into()),
                machine: Some(machine.to_string()),
                os_user: None,
                account_id: None,
                project: None,
                session_id: Some(conversation.to_string()),
                agent: Some("Grok Build (app)".into()),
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
                    NormalizedUsage { input_total: input.filter(|v| *v > 0).map(|v| v as u64), output_total: output.filter(|v| *v > 0).map(|v| v as u64), ..Default::default() }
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
        if n < BATCH {
            return Ok(out);
        }
    }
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

/// Background reader: once a minute, when the app's state file changed, read the new message rows.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>, machine: String) {
    let _ = std::thread::Builder::new().name("geeknet-grok-desktop".into()).spawn(move || {
        let mut last_rowid = 0i64;
        let mut last_stamp = None;
        let mut models = HashMap::new();
        loop {
            if let Some(path) = default_db_path() {
                let now_stamp = stamp(&path);
                if now_stamp.is_some() && now_stamp != last_stamp {
                    // first read after start: the last 8 days only (older rows were stored by earlier runs)
                    let not_before = (last_rowid == 0).then(|| (chrono::Utc::now() - chrono::Duration::days(8)).to_rfc3339());
                    match open_read_only(&path).and_then(|c| scan(&c, last_rowid, &machine, not_before.as_deref(), &mut models)) {
                        Ok(s) => {
                            last_rowid = s.last_rowid;
                            last_stamp = now_stamp;
                            for o in s.observations {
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

    #[test]
    fn counts_sent_messages_and_reads_nothing_private() {
        let c = db();
        put(&c, "bubbleId:conv-1:b1", r#"{"type":1,"createdAt":"2026-12-13T12:00:00.000Z","text":"SECRET PROMPT","tokenCount":{"inputTokens":0,"outputTokens":0},"modelInfo":{"modelName":"grok-4.7"}}"#);
        put(&c, "bubbleId:conv-1:b2", r#"{"type":2,"createdAt":"2026-12-13T12:00:03.000Z","text":"SECRET ANSWER","tokenCount":{"inputTokens":0,"outputTokens":0}}"#);
        put(&c, "bubbleId:conv-1:b3", r#"{"type":2,"createdAt":1797163210000,"tokenCount":{"inputTokens":1200,"outputTokens":80}}"#);
        put(&c, "composerData:conv-1", r#"{"contextTokensUsed":23041,"usageData":{}}"#);
        put(&c, "cursorAuth/accessToken", "SECRET TOKEN");
        put(&c, "bubbleId:conv-2:b1", "not json");
        put(&c, "bubbleId:conv-3:old", r#"{"type":1,"createdAt":"2026-11-01T00:00:00Z","modelInfo":{"modelName":"claude-fable-5"}}"#);
        let mut models = HashMap::new();
        let s = scan(&c, 0, "pc", Some("2026-12-06T00:00:00+00:00"), &mut models).unwrap();
        assert_eq!(s.observations.len(), 2);
        let (msg, reply) = (&s.observations[0], &s.observations[1]);
        assert_eq!(msg.source, SOURCE);
        assert_eq!(msg.source_event_id, "bubbleId:conv-1:b1");
        assert_eq!(msg.provider.as_deref(), Some("xai"));
        assert_eq!(msg.model_reported.as_deref(), Some("grok-4.7"));
        assert_eq!(msg.session_id.as_deref(), Some("conv-1"));
        assert!(msg.usage.is_empty(), "0 in the file is unknown, not zero");
        assert_eq!(reply.usage.input_total, Some(1200));
        assert_eq!(reply.usage.output_total, Some(80));
        assert_eq!(reply.model_reported.as_deref(), Some("grok-4.7"), "model of the conversation");
        assert!(reply.event_time.as_deref().unwrap().starts_with("2026-12-1"));
        let all = format!("{:?}", s.observations);
        assert!(!all.contains("SECRET"));
        // nothing new: nothing returned; a new message is picked up by rowid
        assert!(scan(&c, s.last_rowid, "pc", None, &mut models).unwrap().observations.is_empty());
        put(&c, "bubbleId:conv-3:new", r#"{"type":1,"createdAt":"2026-12-13T13:00:00Z","modelInfo":{"modelName":"claude-fable-5"}}"#);
        let s2 = scan(&c, s.last_rowid, "pc", None, &mut models).unwrap();
        assert_eq!(s2.observations.len(), 1);
        assert_eq!(s2.observations[0].provider.as_deref(), Some("anthropic"));
    }

    #[test]
    fn another_layout_is_an_error_not_a_guess() {
        let c = Connection::open_in_memory().unwrap();
        c.execute_batch("CREATE TABLE ItemTable (key TEXT, value BLOB);").unwrap();
        assert!(scan(&c, 0, "pc", None, &mut HashMap::new()).is_err());
    }
}
