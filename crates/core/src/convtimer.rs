//! Automatic timer per AI conversation (hour bank).
//!
//! Every conversation the app sees live (Claude Code session start / prompt hooks, telemetry of
//! any provider that carries a session id) gets its own timer the moment it is first seen, so the
//! measurement starts without waiting for the owner. Many conversations can run at the same time,
//! across tools, accounts and clients: each one is measured on its own.
//!
//! A timer ends after `idle` minutes without activity (end = last activity) or by hand. The owner
//! can assign a client project at any time: right away from the pop-up, or after it ended. Once a
//! timer is both ended and assigned, its measured minutes become a *draft* time entry, which goes
//! through the normal approval → hour-bank flow (nothing is deducted without approval).
//!
//! What is measured: wall time from the first live signal to the last activity of the conversation
//! (not the owner's reading/thinking time after the last answer). Old activity replayed from log
//! files never starts a timer.

use crate::biz::local_date;
use crate::store::{now, Result, Store, StoreError};
use chrono::{DateTime, Duration, Utc};
use rusqlite::{params, OptionalExtension};
use serde::{Deserialize, Serialize};

/// Setting: minutes without activity after which a conversation timer ends (default 15).
pub const SETTING_IDLE_MIN: &str = "conv_timer_idle_min";
/// Setting: "0" turns the automatic conversation timers off.
pub const SETTING_ENABLED: &str = "conv_timer_enabled";
/// Setting: "0" keeps measuring but shows no pop-up.
pub const SETTING_POPUP: &str = "conv_timer_popup";
/// Setting: "0" turns off the Fable alarm (pop-up opening by itself when a Fable conversation starts).
pub const SETTING_FABLE_ALARM: &str = "fable_alarm";
/// Setting: "1" keeps the Fable alarm silent (the pop-up still opens); follows "נא לא להפריע".
pub const SETTING_FABLE_QUIET: &str = "fable_alarm_quiet";
/// A Fable conversation counts as active this long after its last request (same as the screens).
pub const FABLE_ACTIVE_MIN: i64 = 10;
pub const DEFAULT_IDLE_MIN: i64 = 15;
/// Activity older than this (e.g. a log file read after a restart) never starts a new timer.
pub const LIVE_WINDOW_MIN: i64 = 10;
/// `end_reason` marker: the owner chose "anonymous" (no client, no project). The timer keeps
/// measuring, never asks again, closes without a time entry, and later segments of the same
/// conversation start anonymous too.
pub const ANON: &str = "anonymous";
/// Ended timers shorter than this that nobody assigned are dropped as noise (opened and closed).
pub const MIN_RECORD_SECS: i64 = 30;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct ConvTimer {
    pub id: i64,
    pub provider: String,
    pub session_id: String,
    pub tool: Option<String>,
    pub title: Option<String>,
    pub folder: Option<String>,
    pub started_at: String,
    pub last_activity_at: String,
    pub ended_at: Option<String>,
    pub state: String,
    pub end_reason: Option<String>,
    pub project_id: Option<i64>,
    pub project_name: Option<String>,
    pub client_id: Option<i64>,
    pub client_name: Option<String>,
    pub work_item_id: Option<i64>,
    pub time_entry_id: Option<i64>,
    /// false = measured and recorded in the project's hours, but never charged.
    pub billable: bool,
    /// Measured seconds so far (running: until now; ended: until the end).
    pub seconds: i64,
    /// Where a click jumps back into the conversation (see `subs::conversation_link`).
    #[serde(default)]
    pub open_link: Option<String>,
}

/// What the pop-up should show now: new timers and ended timers still waiting for a project.
#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct TimerNews {
    pub started: Vec<i64>,
    pub ended_unassigned: Vec<i64>,
}

fn parse(ts: &str) -> Option<DateTime<Utc>> {
    DateTime::parse_from_rfc3339(ts).ok().map(|d| d.with_timezone(&Utc))
}

impl Store {
    pub fn conv_timers_enabled(&self) -> Result<bool> {
        Ok(self.get_setting(SETTING_ENABLED)?.as_deref() != Some("0"))
    }

    pub fn conv_timer_idle_min(&self) -> Result<i64> {
        Ok(self.get_setting(SETTING_IDLE_MIN)?.and_then(|v| v.parse::<i64>().ok()).filter(|m| (1..=240).contains(m)).unwrap_or(DEFAULT_IDLE_MIN))
    }

    /// A live signal from a conversation: starts its timer if none runs, else extends it.
    /// `at` is when the activity happened (None = now). Returns the new timer id when one started.
    pub fn touch_conv_timer(&self, provider: Option<&str>, session_id: &str, tool: Option<&str>, at: Option<&str>) -> Result<Option<i64>> {
        let sid = session_id.trim();
        if sid.is_empty() || sid.len() > 200 || !self.conv_timers_enabled()? {
            return Ok(None);
        }
        let provider = provider.unwrap_or("").trim();
        let now_t = Utc::now();
        // future timestamps (clock skew) count as now
        let at_t = at.and_then(parse).map(|t| t.min(now_t)).unwrap_or(now_t);
        let at_s = at_t.to_rfc3339();
        #[allow(clippy::type_complexity)]
        let last: Option<(i64, String, String, Option<i64>, Option<i64>, Option<String>, bool)> = self
            .conn
            .query_row(
                "SELECT id, state, MAX(COALESCE(ended_at, last_activity_at), last_activity_at), project_id, work_item_id, end_reason, billable FROM conversation_timers WHERE provider=?1 AND session_id=?2 ORDER BY id DESC LIMIT 1",
                params![provider, sid],
                |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?, r.get(3)?, r.get(4)?, r.get(5)?, r.get(6)?)),
            )
            .optional()?;
        if let Some((id, state, last_at, ..)) = &last {
            // The computer slept or the app was closed: the time until this activity was not work.
            // The segment ends where the work stopped (the next sweep records it), and a new one starts.
            let gap = state == "running" && parse(last_at).is_some_and(|l| at_t - l > Duration::minutes(self.conv_timer_idle_min().unwrap_or(DEFAULT_IDLE_MIN)));
            if gap {
                self.conn.execute(
                    "UPDATE conversation_timers SET state='ended', ended_at=last_activity_at, end_reason=CASE WHEN end_reason='anonymous' THEN end_reason ELSE 'idle' END WHERE id=?1 AND state='running'",
                    [id],
                )?;
            } else if state == "running" {
                if parse(last_at).is_none_or(|l| at_t > l) {
                    self.conn.execute("UPDATE conversation_timers SET last_activity_at=?2 WHERE id=?1", params![id, at_s])?;
                }
                return Ok(None);
            }
            // activity that belongs to a segment that already ended is not a new start
            if parse(last_at).is_some_and(|l| at_t <= l) {
                return Ok(None);
            }
            // the owner said "not billable" while the conversation was still going: its further
            // activity (until it goes idle) belongs to that answer, not to a new timer and pop-up
            let idle = Duration::minutes(self.conv_timer_idle_min()?);
            let recent = parse(last_at).is_some_and(|l| at_t - l < idle);
            if state == "dismissed" && last.as_ref().and_then(|l| l.5.as_deref()) == Some("dismissed") && recent {
                self.conn.execute("UPDATE conversation_timers SET last_activity_at=?2 WHERE id=?1", params![id, at_s])?;
                return Ok(None);
            }
        }
        if now_t - at_t > Duration::minutes(LIVE_WINDOW_MIN) {
            return Ok(None);
        }
        // the previous segment's project (or the conversation's / folder's) carries over
        let (project_id, work_item_id) = match &last {
            Some((_, _, _, p @ Some(_), w, ..)) => (*p, *w),
            _ => {
                let folder = self.session_project(sid)?;
                (self.project_of_session(Some(sid), folder.as_deref())?, None)
            }
        };
        // an anonymous conversation stays anonymous (and quiet) in its next segments
        let anon = project_id.is_none() && last.as_ref().is_some_and(|l| l.5.as_deref() == Some(ANON));
        // so does the billing channel the owner chose for it
        let billable = last.as_ref().is_none_or(|l| l.6);
        let idle_d = Duration::minutes(self.conv_timer_idle_min()?);
        // stopped by hand but still working on the same project: carry on measuring without asking again
        let resumed_assigned = project_id.is_some()
            && last.as_ref().is_some_and(|l| l.5.as_deref() == Some("manual") && parse(&l.2).is_some_and(|e| at_t - e < idle_d));
        let tool = tool.map(str::trim).filter(|t| !t.is_empty()).map(|t| t.chars().take(60).collect::<String>());
        self.conn.execute(
            "INSERT INTO conversation_timers(provider,session_id,tool,started_at,last_activity_at,state,project_id,work_item_id,end_reason,notified_start,notified_end,created_at,billable)
             VALUES(?1,?2,?3,?4,?4,'running',?5,?6,?7,?8,?8,?9,?10)",
            params![provider, sid, tool, at_s, project_id, work_item_id, anon.then_some(ANON), (anon || resumed_assigned) as i64, now(), billable],
        )?;
        Ok(Some(self.conn.last_insert_rowid()))
    }

    /// End timers idle for longer than the setting; record those that have a project.
    /// Returns how many timers ended.
    pub fn sweep_conv_timers(&mut self) -> Result<usize> {
        let idle = self.conv_timer_idle_min()?;
        let cutoff = Utc::now() - Duration::minutes(idle);
        let ids: Vec<i64> = {
            let mut st = self.conn.prepare("SELECT id, last_activity_at FROM conversation_timers WHERE state='running'")?;
            let rows = st.query_map([], |r| Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?)))?;
            rows.filter_map(|r| r.ok()).filter(|(_, l)| parse(l).is_none_or(|l| l < cutoff)).map(|(id, _)| id).collect()
        };
        for id in &ids {
            self.conn.execute(
                "UPDATE conversation_timers SET state='ended', ended_at=last_activity_at, end_reason=CASE WHEN end_reason='anonymous' THEN end_reason ELSE 'idle' END WHERE id=?1 AND state='running'",
                [id],
            )?;
            self.settle_conv_timer(*id)?;
        }
        // segments that `touch_conv_timer` ended because of a gap still need their draft entry
        let waiting: Vec<i64> = {
            let mut st = self.conn.prepare("SELECT id FROM conversation_timers WHERE state='ended' AND time_entry_id IS NULL")?;
            let rows = st.query_map([], |r| r.get(0))?;
            rows.collect::<std::result::Result<_, _>>()?
        };
        let mut late = 0;
        for id in waiting.iter().filter(|id| !ids.contains(id)) {
            self.settle_conv_timer(*id)?;
            late += self.get_conv_timer(*id)?.is_some_and(|t| t.state != "ended") as usize;
        }
        Ok(ids.len() + late)
    }

    /// Stop a timer by hand now (the owner says the conversation is over).
    pub fn stop_conv_timer(&mut self, id: i64, actor: &str) -> Result<ConvTimer> {
        let t = now();
        let n = self.conn.execute(
            "UPDATE conversation_timers SET state='ended', ended_at=?2, last_activity_at=?2, end_reason=CASE WHEN end_reason='anonymous' THEN end_reason ELSE 'manual' END WHERE id=?1 AND state='running'",
            params![id, t],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid("timer is not running".into()));
        }
        self.audit(actor, "conv_timer_stop", &id.to_string(), "ok", None)?;
        self.settle_conv_timer(id)?;
        self.get_conv_timer(id)?.ok_or_else(|| StoreError::Invalid("vanished".into()))
    }

    /// Assign (or change) the client project of a timer, running or ended. Also assigns the
    /// conversation itself when it has no project yet, so its later activity follows.
    pub fn assign_conv_timer(&mut self, id: i64, project_id: i64, work_item_id: Option<i64>, actor: &str) -> Result<ConvTimer> {
        let cur = self.get_conv_timer(id)?.ok_or_else(|| StoreError::Invalid("no such timer".into()))?;
        if matches!(cur.state.as_str(), "recorded" | "dismissed") {
            return Err(StoreError::Invalid("this timer is already closed; change its time entry instead".into()));
        }
        if self.get_project(project_id)?.is_none() {
            return Err(StoreError::Invalid("no such project".into()));
        }
        if let Some(w) = work_item_id {
            let p: Option<i64> = self.conn.query_row("SELECT project_id FROM work_items WHERE id=?1", [w], |r| r.get(0)).optional()?;
            if p != Some(project_id) {
                return Err(StoreError::Invalid("work item belongs to another project".into()));
            }
        }
        // a project replaces an earlier "anonymous" choice
        self.conn.execute(
            "UPDATE conversation_timers SET project_id=?2, work_item_id=?3, end_reason=CASE WHEN end_reason='anonymous' THEN NULL ELSE end_reason END WHERE id=?1",
            params![id, project_id, work_item_id],
        )?;
        let free: Option<String> = self
            .conn
            .query_row(
                "SELECT id FROM conversations WHERE provider IS ?1 AND source_session_id=?2 AND project_id IS NULL",
                params![if cur.provider.is_empty() { None } else { Some(cur.provider.as_str()) }, cur.session_id],
                |r| r.get(0),
            )
            .optional()?;
        if let Some(conv) = free {
            self.conn.execute("UPDATE conversations SET project_id=?2, work_item_id=?3 WHERE id=?1", params![conv, project_id, work_item_id])?;
            self.forget_choices(&std::collections::HashMap::from([(conv.as_str(), true)]), Some(project_id))?;
        }
        self.audit(actor, "conv_timer_assign", &id.to_string(), "ok", Some(&format!("project={project_id} item={work_item_id:?}")))?;
        self.settle_conv_timer(id)?;
        self.get_conv_timer(id)?.ok_or_else(|| StoreError::Invalid("vanished".into()))
    }

    /// Choose the channel of an open timer: billable, or measured without billing. The measuring
    /// itself does not change, and later segments of the conversation keep the choice.
    pub fn set_conv_timer_billable(&self, id: i64, billable: bool, actor: &str) -> Result<()> {
        let n = self.conn.execute("UPDATE conversation_timers SET billable=?2 WHERE id=?1 AND state IN ('running','ended')", params![id, billable])?;
        if n == 0 {
            return Err(StoreError::Invalid("this timer is already closed; change its time entry instead".into()));
        }
        self.audit(actor, "conv_timer_billable", &id.to_string(), "ok", Some(if billable { "billable" } else { "not_billable" }))
    }

    /// Not client work: close the timer without any time entry (audited).
    pub fn dismiss_conv_timer(&self, id: i64, actor: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE conversation_timers SET state='dismissed', ended_at=COALESCE(ended_at,?2), end_reason=COALESCE(end_reason,'dismissed') WHERE id=?1 AND state IN ('running','ended')",
            params![id, now()],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid("timer is already closed".into()));
        }
        self.audit(actor, "conv_timer_dismiss", &id.to_string(), "ok", None)
    }

    /// No client, no project: the timer keeps measuring (if running) but stops asking. When it ends
    /// it closes without a time entry; the measured time stays visible in the list.
    pub fn anonymous_conv_timer(&mut self, id: i64, actor: &str) -> Result<()> {
        let n = self.conn.execute(
            "UPDATE conversation_timers SET end_reason='anonymous', project_id=NULL, work_item_id=NULL, notified_start=1, notified_end=1 WHERE id=?1 AND state IN ('running','ended')",
            [id],
        )?;
        if n == 0 {
            return Err(StoreError::Invalid("timer is already closed".into()));
        }
        self.audit(actor, "conv_timer_anonymous", &id.to_string(), "ok", None)?;
        self.settle_conv_timer(id)
    }

    /// An ended timer with a project becomes a draft time entry (once). A very short ended timer
    /// nobody assigned is dropped as noise.
    fn settle_conv_timer(&mut self, id: i64) -> Result<()> {
        let Some(t) = self.get_conv_timer(id)? else { return Ok(()) };
        if t.state != "ended" {
            return Ok(());
        }
        let Some(project_id) = t.project_id else {
            if t.end_reason.as_deref() == Some(ANON) {
                self.conn.execute("UPDATE conversation_timers SET state='dismissed' WHERE id=?1 AND state='ended'", [id])?;
            } else if t.seconds < MIN_RECORD_SECS {
                self.conn.execute("UPDATE conversation_timers SET state='dismissed', end_reason='too_short' WHERE id=?1 AND state='ended'", [id])?;
            }
            return Ok(());
        };
        let minutes = ((t.seconds.max(0) + 30) / 60).max(1);
        let day = local_date(&t.started_at, self.report_tz()?).map(|d| d.to_string()).unwrap_or_else(|| t.started_at.chars().take(10).collect());
        let tool = t.tool.clone().unwrap_or_else(|| "AI".into());
        let desc = match &t.title {
            Some(title) => format!("שיחה ({tool}): {title}"),
            None => format!("שיחה ({tool})"),
        };
        let desc: String = desc.chars().take(1000).collect();
        let tx = self.conn.transaction()?;
        tx.execute(
            "INSERT INTO time_entries(project_id,work_item_id,user_name,source,started_at,ended_at,minutes,work_date,description,state,created_at,billable)
             VALUES(?1,?2,'owner','timer',?3,?4,?5,?6,?7,'draft',?8,?9)",
            params![project_id, t.work_item_id, t.started_at, t.ended_at, minutes, day, desc, now(), t.billable],
        )?;
        let entry = tx.last_insert_rowid();
        tx.execute("UPDATE conversation_timers SET state='recorded', time_entry_id=?2 WHERE id=?1 AND state='ended'", params![id, entry])?;
        tx.commit()?;
        Ok(())
    }

    pub fn get_conv_timer(&self, id: i64) -> Result<Option<ConvTimer>> {
        Ok(self.query_conv_timers("WHERE t.id=?1", params![id])?.into_iter().next())
    }

    /// Running timers, ended ones waiting for a project, and the last `recent` closed ones.
    pub fn list_conv_timers(&self, recent: u32) -> Result<Vec<ConvTimer>> {
        let mut open = self.query_conv_timers("WHERE t.state IN ('running','ended')", [])?;
        let mut done = self.query_conv_timers("WHERE t.state IN ('recorded','dismissed') AND t.end_reason IS NOT 'too_short'", [])?;
        done.truncate(recent as usize);
        open.append(&mut done);
        Ok(open)
    }

    fn query_conv_timers(&self, filter: &str, p: impl rusqlite::Params) -> Result<Vec<ConvTimer>> {
        let sql = format!(
            "SELECT t.id,t.provider,t.session_id,t.tool,
                    (SELECT COALESCE(c.manual_title,c.source_title,c.first_message_title) FROM conversations c WHERE c.source_session_id=t.session_id LIMIT 1),
                    (SELECT project FROM session_projects s WHERE s.session_id=t.session_id),
                    t.started_at,t.last_activity_at,t.ended_at,t.state,t.end_reason,t.project_id,p.name,p.client_id,cl.name,t.work_item_id,t.time_entry_id,
                    (SELECT c.channel FROM conversations c WHERE c.source_session_id=t.session_id LIMIT 1),t.billable
               FROM conversation_timers t LEFT JOIN biz_projects p ON p.id=t.project_id LEFT JOIN clients cl ON cl.id=p.client_id
               {filter} ORDER BY t.id DESC"
        );
        let mut st = self.conn.prepare(&sql)?;
        let now_t = Utc::now();
        let rows = st.query_map(p, |r| {
            let started: String = r.get(6)?;
            let ended: Option<String> = r.get(8)?;
            let end_t = ended.as_deref().and_then(parse).unwrap_or(now_t);
            let seconds = parse(&started).map(|s| (end_t - s).num_seconds().max(0)).unwrap_or(0);
            let provider: String = r.get(1)?;
            let session_id: String = r.get(2)?;
            let channel: Option<String> = r.get(17)?;
            let open_link = crate::subs::conversation_link(&provider, &session_id, channel.as_deref());
            Ok(ConvTimer {
                id: r.get(0)?,
                provider,
                session_id,
                tool: r.get(3)?,
                title: r.get(4)?,
                folder: r.get(5)?,
                started_at: started,
                last_activity_at: r.get(7)?,
                ended_at: ended,
                state: r.get(9)?,
                end_reason: r.get(10)?,
                project_id: r.get(11)?,
                project_name: r.get(12)?,
                client_id: r.get(13)?,
                client_name: r.get(14)?,
                work_item_id: r.get(15)?,
                time_entry_id: r.get(16)?,
                billable: r.get(18)?,
                seconds,
                open_link,
            })
        })?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }

    /// Timers the owner has not been told about yet; marks them as told.
    pub fn take_conv_timer_news(&self) -> Result<TimerNews> {
        let ids = |sql: &str| -> Result<Vec<i64>> {
            let mut st = self.conn.prepare(sql)?;
            let rows = st.query_map([], |r| r.get(0))?;
            Ok(rows.collect::<std::result::Result<_, _>>()?)
        };
        let started = ids("SELECT id FROM conversation_timers WHERE notified_start=0 AND state='running'")?;
        let ended_unassigned = ids("SELECT id FROM conversation_timers WHERE notified_end=0 AND state='ended' AND project_id IS NULL")?;
        self.conn.execute("UPDATE conversation_timers SET notified_start=1 WHERE notified_start=0", [])?;
        self.conn.execute("UPDATE conversation_timers SET notified_end=1 WHERE notified_end=0 AND state<>'running'", [])?;
        Ok(TimerNews { started, ended_unassigned })
    }

    /// Conversations with a request on a Fable model in the last `FABLE_ACTIVE_MIN` minutes.
    /// The background loop uses it to open the timer pop-up even while every window is hidden.
    pub fn active_fable_sessions(&self) -> Result<Vec<String>> {
        let cutoff = (Utc::now() - Duration::minutes(FABLE_ACTIVE_MIN)).to_rfc3339();
        let mut st = self.conn.prepare(
            "SELECT DISTINCT session_id FROM requests
             WHERE session_id IS NOT NULL AND last_seen_at >= ?1
               AND lower(COALESCE(model_reported, model_requested, model_displayed, '')) LIKE '%fable%'",
        )?;
        let rows = st.query_map([cutoff], |r| r.get(0))?;
        Ok(rows.collect::<std::result::Result<_, _>>()?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn store_with_project() -> (Store, i64) {
        let s = Store::open_in_memory().unwrap();
        let c = s.add_client("Acme", "client", None, None).unwrap();
        let p = s.add_project(c, "Site", "retainer").unwrap();
        (s, p)
    }

    #[test]
    fn active_fable_sessions_only_recent_fable_requests() {
        let mut s = Store::open_in_memory().unwrap();
        let obs = |id: &str, sess: &str, model: &str, min: i64| crate::model::Observation {
            source: "test".into(),
            source_event_id: id.into(),
            provider: Some("anthropic".into()),
            session_id: Some(sess.into()),
            model_reported: Some(model.into()),
            status: Some("ok".into()),
            event_time: Some(ago(min)),
            started_at: Some(ago(min)),
            is_final: true,
            ..Default::default()
        };
        s.ingest(&obs("a", "fable-now", "claude-Fable-5-2", 1)).unwrap();
        s.ingest(&obs("b", "fable-now", "claude-fable-5-2", 2)).unwrap();
        s.ingest(&obs("c", "fable-old", "claude-fable-5-2", 30)).unwrap();
        s.ingest(&obs("d", "sonnet-now", "claude-sonnet-5-5", 1)).unwrap();
        assert_eq!(s.active_fable_sessions().unwrap(), vec!["fable-now".to_string()]);
    }

    fn ago(min: i64) -> String {
        (Utc::now() - Duration::minutes(min)).to_rfc3339()
    }

    #[test]
    fn unbilled_channel_is_measured_recorded_and_never_charged() {
        let (mut s, p) = store_with_project();
        let client = s.get_project(p).unwrap().unwrap().client_id;
        let c = s
            .add_contract(&crate::biz::Contract { client_id: client, name: "Bank".into(), period_start: "2020-01-01".into(), ..Default::default() }, 600, "owner")
            .unwrap();
        let id = s.touch_conv_timer(Some("anthropic"), "s1", Some("Claude Code"), Some(&ago(5))).unwrap().unwrap();
        s.set_conv_timer_billable(id, false, "owner").unwrap();
        s.assign_conv_timer(id, p, None, "owner").unwrap();
        assert_eq!(s.get_conv_timer(id).unwrap().unwrap().state, "running", "keeps measuring");
        let entry = s.stop_conv_timer(id, "owner").unwrap().time_entry_id.unwrap();
        let e = s.get_time_entry(entry).unwrap().unwrap();
        assert!(!e.billable && e.minutes.unwrap() >= 4);
        assert_eq!(s.bank_balance(c, None).unwrap().pending_minutes, 0);
        let e = s.approve_time_entry(entry, "owner").unwrap();
        assert_eq!((e.state.as_str(), e.deducted_minutes, e.overage_minutes), ("approved", 0, 0));
        assert_eq!(s.bank_balance(c, None).unwrap().balance_minutes, 600);
        assert!(s.set_time_entry_billable(entry, true, "owner").is_err(), "approved entries are only corrected");
        // the next segment of the same conversation keeps the choice; other conversations are billable
        let next = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap();
        if let Some(n) = next {
            assert!(!s.get_conv_timer(n).unwrap().unwrap().billable);
        }
        let other = s.touch_conv_timer(Some("anthropic"), "s2", None, None).unwrap().unwrap();
        assert!(s.get_conv_timer(other).unwrap().unwrap().billable);
    }

    #[test]
    fn starts_immediately_and_runs_in_parallel() {
        let (s, _) = store_with_project();
        let a = s.touch_conv_timer(Some("anthropic"), "s1", Some("Claude Code"), None).unwrap();
        let b = s.touch_conv_timer(Some("openai"), "s2", Some("Codex"), None).unwrap();
        let c = s.touch_conv_timer(Some("anthropic"), "s3", None, None).unwrap();
        assert!(a.is_some() && b.is_some() && c.is_some());
        // more activity of the same conversation does not start another timer
        assert_eq!(s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap(), None);
        let list = s.list_conv_timers(10).unwrap();
        assert_eq!(list.iter().filter(|t| t.state == "running").count(), 3);
        let news = s.take_conv_timer_news().unwrap();
        assert_eq!(news.started.len(), 3);
        assert!(s.take_conv_timer_news().unwrap().started.is_empty(), "told once");
    }

    #[test]
    fn old_replayed_activity_never_starts_a_timer() {
        let (s, _) = store_with_project();
        assert_eq!(s.touch_conv_timer(Some("anthropic"), "old", None, Some(&ago(60))).unwrap(), None);
        assert!(s.list_conv_timers(10).unwrap().is_empty());
    }

    #[test]
    fn idle_end_then_assign_records_a_draft_entry() {
        let (mut s, p) = store_with_project();
        let id = s.touch_conv_timer(Some("anthropic"), "s1", Some("Claude Code"), Some(&ago(9))).unwrap().unwrap();
        // last activity 2 minutes after the start, then silence
        s.conn.execute("UPDATE conversation_timers SET last_activity_at=?2 WHERE id=?1", params![id, ago(7)]).unwrap();
        s.set_setting(SETTING_IDLE_MIN, "5").unwrap();
        assert_eq!(s.sweep_conv_timers().unwrap(), 1);
        let t = s.get_conv_timer(id).unwrap().unwrap();
        assert_eq!(t.state, "ended");
        assert_eq!(t.seconds / 60, 2);
        assert_eq!(s.take_conv_timer_news().unwrap().ended_unassigned, vec![id]);
        // assigned after the end: becomes a draft time entry of 2 minutes
        let t = s.assign_conv_timer(id, p, None, "owner").unwrap();
        assert_eq!(t.state, "recorded");
        let e = s.get_time_entry(t.time_entry_id.unwrap()).unwrap().unwrap();
        assert_eq!((e.minutes, e.state.as_str(), e.project_id), (Some(2), "draft", p));
        assert!(s.assign_conv_timer(id, p, None, "owner").is_err(), "closed timers cannot be re-assigned");
    }

    #[test]
    fn assigned_while_running_records_on_stop_and_next_segment_keeps_project() {
        let (mut s, p) = store_with_project();
        let id = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().unwrap();
        s.assign_conv_timer(id, p, None, "owner").unwrap();
        assert_eq!(s.get_conv_timer(id).unwrap().unwrap().state, "running");
        let t = s.stop_conv_timer(id, "owner").unwrap();
        assert_eq!(t.state, "recorded");
        assert_eq!(s.get_time_entry(t.time_entry_id.unwrap()).unwrap().unwrap().minutes, Some(1));
        // the conversation continues later: a new segment, already assigned
        std::thread::sleep(std::time::Duration::from_millis(5));
        let id2 = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().unwrap();
        assert_ne!(id, id2);
        assert_eq!(s.get_conv_timer(id2).unwrap().unwrap().project_id, Some(p));
    }

    #[test]
    fn short_unassigned_timer_is_dropped_and_dismiss_leaves_no_entry() {
        let (mut s, _) = store_with_project();
        let id = s.touch_conv_timer(Some("x"), "blip", None, None).unwrap().unwrap();
        s.stop_conv_timer(id, "owner").unwrap();
        assert_eq!(s.get_conv_timer(id).unwrap().unwrap().state, "dismissed");
        let id2 = s.touch_conv_timer(Some("x"), "chat", None, None).unwrap().unwrap();
        s.dismiss_conv_timer(id2, "owner").unwrap();
        assert_eq!(s.get_conv_timer(id2).unwrap().unwrap().time_entry_id, None);
        assert!(s.list_time_entries(None, None, None, None).unwrap().is_empty());
    }

    #[test]
    fn anonymous_keeps_measuring_stays_quiet_and_leaves_no_entry() {
        let (mut s, p) = store_with_project();
        let id = s.touch_conv_timer(Some("anthropic"), "anon", None, Some(&ago(3))).unwrap().unwrap();
        let _ = s.take_conv_timer_news().unwrap();
        s.anonymous_conv_timer(id, "owner").unwrap();
        let t = s.get_conv_timer(id).unwrap().unwrap();
        assert_eq!((t.state.as_str(), t.end_reason.as_deref(), t.project_id), ("running", Some(ANON), None));
        let t = s.stop_conv_timer(id, "owner").unwrap();
        assert_eq!((t.state.as_str(), t.end_reason.as_deref(), t.time_entry_id), ("dismissed", Some(ANON), None));
        assert!(t.seconds >= 170, "measured time is kept");
        assert!(s.take_conv_timer_news().unwrap().ended_unassigned.is_empty(), "does not ask again");
        // the conversation goes on: the next segment is anonymous and does not pop up
        std::thread::sleep(std::time::Duration::from_millis(5));
        let id2 = s.touch_conv_timer(Some("anthropic"), "anon", None, None).unwrap().unwrap();
        assert_eq!(s.get_conv_timer(id2).unwrap().unwrap().end_reason.as_deref(), Some(ANON));
        assert!(s.take_conv_timer_news().unwrap().started.is_empty());
        // a project can still be chosen later and replaces "anonymous"
        let t = s.assign_conv_timer(id2, p, None, "owner").unwrap();
        assert_eq!((t.end_reason, t.project_id), (None, Some(p)));
        assert!(s.list_time_entries(None, None, None, None).unwrap().is_empty());
    }

    #[test]
    fn not_billable_while_running_does_not_pop_up_again() {
        let (mut s, p) = store_with_project();
        let id = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().unwrap();
        s.take_conv_timer_news().unwrap();
        s.dismiss_conv_timer(id, "owner").unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        // the agent keeps working: no new timer, no pop-up
        assert_eq!(s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap(), None);
        assert!(s.take_conv_timer_news().unwrap().started.is_empty());
        // much later the conversation comes back: that is new work, asked again
        s.conn.execute("UPDATE conversation_timers SET ended_at=?2, last_activity_at=?2 WHERE id=?1", params![id, ago(40)]).unwrap();
        assert!(s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().is_some());
        // stopped by hand on a project, then more activity: measured on, quietly
        let id2 = s.list_conv_timers(1).unwrap()[0].id;
        s.assign_conv_timer(id2, p, None, "owner").unwrap();
        s.stop_conv_timer(id2, "owner").unwrap();
        s.take_conv_timer_news().unwrap();
        std::thread::sleep(std::time::Duration::from_millis(5));
        let id3 = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().unwrap();
        assert_eq!(s.get_conv_timer(id3).unwrap().unwrap().project_id, Some(p));
        assert!(s.take_conv_timer_news().unwrap().started.is_empty());
    }

    /// The computer slept at night with a timer running, and the next prompt arrived before a sweep.
    #[test]
    fn sleep_is_not_counted_as_work() {
        let (mut s, p) = store_with_project();
        let id = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().unwrap();
        s.assign_conv_timer(id, p, None, "owner").unwrap();
        s.conn.execute("UPDATE conversation_timers SET started_at=?2, last_activity_at=?3 WHERE id=?1", params![id, ago(910), ago(900)]).unwrap();
        let next = s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap().expect("a new segment starts");
        assert_ne!(next, id);
        assert_eq!(s.sweep_conv_timers().unwrap(), 1);
        assert_eq!(s.sweep_conv_timers().unwrap(), 0, "recorded once");
        let night = s.get_conv_timer(id).unwrap().unwrap();
        assert_eq!(night.state, "recorded");
        assert_eq!(s.get_time_entry(night.time_entry_id.unwrap()).unwrap().unwrap().minutes, Some(10));
        let now = s.get_conv_timer(next).unwrap().unwrap();
        assert_eq!((now.state.as_str(), now.project_id), ("running", Some(p)), "the project carries over");
    }

    #[test]
    fn switched_off_measures_nothing() {
        let (s, _) = store_with_project();
        s.set_setting(SETTING_ENABLED, "0").unwrap();
        assert_eq!(s.touch_conv_timer(Some("anthropic"), "s1", None, None).unwrap(), None);
    }
}
