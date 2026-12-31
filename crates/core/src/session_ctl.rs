//! Per-conversation control of Claude Code sessions (stop now / pause / hand off), enforced by the
//! app's Claude Code gate hook. Kept in the settings table (`session_ctl:<session id>`), so no
//! schema change. Only Claude Code sessions (CLI or the Code tab of the desktop app) go through the
//! hook; chats on claude.ai and in the desktop chat window cannot be controlled from outside.

use crate::store::{Result, Store};
use rusqlite::params;
use serde::Serialize;

const PREFIX: &str = "session_ctl:";
/// A "stop now" waits this long for the session's next step, then lapses, so it never blocks a
/// prompt typed much later.
pub const STOP_WINDOW_SECS: i64 = 180;

/// What the gate does with a session.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum SessionCtl {
    /// End the current turn at its next step (tool call), once. New prompts are allowed.
    Stop,
    /// Block every prompt and tool call until the user resumes.
    Pause,
    /// Handed off to a new session: blocked for good (until the user undoes it).
    HandedOff,
}

impl SessionCtl {
    pub fn as_str(&self) -> &'static str {
        match self {
            SessionCtl::Stop => "stop",
            SessionCtl::Pause => "pause",
            SessionCtl::HandedOff => "handed_off",
        }
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct SessionCtlRow {
    pub session_id: String,
    pub state: SessionCtl,
    pub since: String,
}

fn valid_sid(sid: &str) -> bool {
    !sid.is_empty() && sid.len() <= 200 && sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_')
}

fn parse(v: &str, now_unix: i64) -> Option<(SessionCtl, String)> {
    let (kind, at) = v.split_once('@')?;
    let at_unix: i64 = at.parse().ok()?;
    let since = chrono::DateTime::from_timestamp(at_unix, 0)?.to_rfc3339();
    match kind {
        "stop" if now_unix - at_unix <= STOP_WINDOW_SECS => Some((SessionCtl::Stop, since)),
        "pause" => Some((SessionCtl::Pause, since)),
        "handed_off" => Some((SessionCtl::HandedOff, since)),
        _ => None,
    }
}

impl Store {
    /// Set (Some) or clear (None) the control of one session, with an audit entry.
    pub fn set_session_ctl(&self, session_id: &str, ctl: Option<SessionCtl>, actor: &str) -> Result<()> {
        if !valid_sid(session_id) {
            return Err(crate::store::StoreError::Invalid("bad session id".into()));
        }
        let key = format!("{PREFIX}{session_id}");
        match &ctl {
            Some(c) => self.set_setting(&key, &format!("{}@{}", c.as_str(), chrono::Utc::now().timestamp()))?,
            None => {
                self.conn.execute("DELETE FROM settings WHERE key=?1", params![key])?;
            }
        }
        self.audit(actor, "session_control", session_id, ctl.as_ref().map(|c| c.as_str()).unwrap_or("resume"), None)
    }

    /// Current control of a session (an old "stop now" has lapsed and reads as None).
    pub fn session_ctl(&self, session_id: &str) -> Result<Option<SessionCtl>> {
        let v = self.get_setting(&format!("{PREFIX}{session_id}"))?;
        Ok(v.and_then(|v| parse(&v, chrono::Utc::now().timestamp())).map(|x| x.0))
    }

    /// The gate's question for one hook event. A "stop now" is used up by the first tool call it
    /// ends; it never blocks a prompt (the user typing again means they want to go on).
    pub fn session_gate(&self, session_id: &str, event: &str) -> Result<Option<SessionCtl>> {
        match self.session_ctl(session_id)? {
            Some(SessionCtl::Stop) if event == "PreToolUse" => {
                self.conn.execute("DELETE FROM settings WHERE key=?1", params![format!("{PREFIX}{session_id}")])?;
                self.audit("gate", "session_control", session_id, "stopped_turn", None)?;
                Ok(Some(SessionCtl::Stop))
            }
            Some(SessionCtl::Stop) => Ok(None),
            other => Ok(other),
        }
    }

    pub fn list_session_ctl(&self) -> Result<Vec<SessionCtlRow>> {
        let mut st = self.conn.prepare("SELECT key, value FROM settings WHERE key LIKE 'session_ctl:%'")?;
        let rows = st.query_map([], |r| Ok((r.get::<_, String>(0)?, r.get::<_, String>(1)?)))?;
        let now = chrono::Utc::now().timestamp();
        let mut out = vec![];
        for r in rows {
            let (k, v) = r?;
            if let Some((state, since)) = parse(&v, now) {
                out.push(SessionCtlRow { session_id: k[PREFIX.len()..].to_string(), state, since });
            }
        }
        Ok(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pause_blocks_everything_until_resume() {
        let s = Store::open_in_memory().unwrap();
        s.set_session_ctl("abc-1", Some(SessionCtl::Pause), "user").unwrap();
        assert_eq!(s.session_gate("abc-1", "UserPromptSubmit").unwrap(), Some(SessionCtl::Pause));
        assert_eq!(s.session_gate("abc-1", "PreToolUse").unwrap(), Some(SessionCtl::Pause));
        assert_eq!(s.session_gate("other", "PreToolUse").unwrap(), None);
        assert_eq!(s.list_session_ctl().unwrap().len(), 1);
        s.set_session_ctl("abc-1", None, "user").unwrap();
        assert_eq!(s.session_gate("abc-1", "PreToolUse").unwrap(), None);
    }

    #[test]
    fn stop_ends_one_turn_and_never_blocks_a_prompt() {
        let s = Store::open_in_memory().unwrap();
        s.set_session_ctl("abc-2", Some(SessionCtl::Stop), "user").unwrap();
        assert_eq!(s.session_gate("abc-2", "UserPromptSubmit").unwrap(), None);
        assert_eq!(s.session_gate("abc-2", "PreToolUse").unwrap(), Some(SessionCtl::Stop));
        assert_eq!(s.session_gate("abc-2", "PreToolUse").unwrap(), None, "used up");
    }

    #[test]
    fn old_stop_lapses_and_bad_ids_are_refused() {
        assert!(parse("stop@100", 100 + STOP_WINDOW_SECS + 1).is_none());
        assert!(parse("handed_off@100", 10_000_000).is_some());
        let s = Store::open_in_memory().unwrap();
        assert!(s.set_session_ctl("x'; DROP", Some(SessionCtl::Pause), "user").is_err());
    }
}
