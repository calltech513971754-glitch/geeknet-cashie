//! Grok Bot desktop app (xAI, Windows): its weekly usage, read from the app's own local cache.
//!
//! Grok Bot keeps small JSON files in `%APPDATA%\Grok Bot\sand-client-persistence\`, one per key,
//! named `<base32 of the key>.blob`. The key `sand.client.slice.account.<account>.weekly-usage.cache`
//! holds what the app's own usage meter shows: `percentUsed`, `nextResetMs`, the plan name and the
//! time it was read (`readAtMs`). Seen on the client's PC (Grok Bot 1.11, plan "Super", 2026-12-21).
//! Only that one file is opened; conversation files, sign-in data and other keys are never read.
//! The format is undocumented, so a file that does not match is ignored (no value, never 0).

use crate::WriterMsg;
use geeknet_core::plan::{StatusReport, WindowReport};
use std::path::{Path, PathBuf};
use std::sync::mpsc::SyncSender;
use std::time::Duration;

pub const SOURCE: &str = "grok_bot_local";
/// Same card as the grok.com page reading; its own row ("Grok Bot").
pub const WINDOW: &str = "seven_day:grok-bot";
const KEY_SUFFIX: &str = ".weekly-usage.cache";

pub fn default_dir() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA").filter(|a| !a.is_empty())?;
    Some(PathBuf::from(appdata).join("Grok Bot").join("sand-client-persistence"))
}

/// RFC 4648 base32 (lower or upper case, no padding) → text.
pub fn base32_name(s: &str) -> Option<String> {
    let mut bits: u64 = 0;
    let mut n = 0u32;
    let mut out = vec![];
    for c in s.bytes() {
        let v = match c {
            b'a'..=b'z' => c - b'a',
            b'A'..=b'Z' => c - b'A',
            b'2'..=b'7' => c - b'2' + 26,
            b'=' => break,
            _ => return None,
        } as u64;
        bits = (bits << 5) | v;
        n += 5;
        if n >= 8 {
            n -= 8;
            out.push((bits >> n) as u8);
            bits &= (1 << n) - 1;
        }
    }
    String::from_utf8(out).ok()
}

/// The weekly-usage file of the signed-in account (the newest one, if several accounts were used).
pub fn usage_file(dir: &Path) -> Option<PathBuf> {
    let rd = std::fs::read_dir(dir).ok()?;
    rd.flatten()
        .filter_map(|e| {
            let name = e.file_name().to_string_lossy().to_string();
            let stem = name.strip_suffix(".blob")?;
            let key = base32_name(stem)?;
            (key.starts_with("sand.client.slice.account.") && key.ends_with(KEY_SUFFIX)).then(|| (e.metadata().and_then(|m| m.modified()).ok(), e.path()))
        })
        .max_by_key(|(t, _)| *t)
        .map(|(_, p)| p)
}

fn ms_to_rfc3339(ms: f64) -> Option<String> {
    (ms.is_finite() && ms > 1.5e12 && ms < 4.0e12).then(|| chrono::DateTime::from_timestamp_millis(ms as i64)).flatten().map(|d| d.to_rfc3339())
}

/// The cache file → the plan window. `None` when the shape is not the one seen.
pub fn parse(s: &str) -> Option<StatusReport> {
    let v: serde_json::Value = serde_json::from_str(s).ok()?;
    let val = v.get("value")?;
    if val.get("kind").and_then(|k| k.as_str()) != Some("present") {
        return None;
    }
    let reading = val.get("reading")?;
    let u = reading.get("usage")?;
    let pct = u.get("percentUsed")?.as_f64().filter(|p| p.is_finite() && (0.0..=100.0).contains(p))?;
    let resets_at = u.get("nextResetMs").and_then(|x| x.as_f64()).and_then(ms_to_rfc3339);
    let observed_at = reading.get("readAtMs").and_then(|x| x.as_f64()).and_then(ms_to_rfc3339);
    Some(StatusReport {
        session_id: "grok:plan".into(),
        session_name: None,
        model: None,
        client_version: None,
        windows: vec![WindowReport { window: WINDOW.into(), used_percentage: pct, resets_at, used_usd: None, limit_usd: None, observed_at: observed_at.clone() }],
        observed_at,
    })
}

/// Every 5 minutes: send the reading when the file changed.
pub fn spawn_scanner(tx: SyncSender<WriterMsg>) {
    let _ = std::thread::Builder::new().name("geeknet-grok-bot".into()).spawn(move || {
        let mut last: Option<String> = None;
        loop {
            if let Some(f) = default_dir().as_deref().and_then(usage_file) {
                if let Ok(s) = std::fs::read_to_string(&f) {
                    if last.as_deref() != Some(s.as_str()) {
                        if let Some(r) = parse(&s) {
                            if tx.send(WriterMsg::ProviderStatus { report: Box::new(r), provider: "xai", source: SOURCE }).is_err() {
                                return;
                            }
                        }
                        last = Some(s);
                    }
                }
            }
            std::thread::sleep(Duration::from_secs(300));
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    const SAMPLE: &str = r#"{"schemaVersion":3,"value":{"kind":"present","selectedTeamId":null,"reading":{"usage":{"percentUsed":3.7007240547063556,"nextResetMs":1798146631868,"isSandTrial":false,"hasNonZeroIncludedLimit":true,"isTeamSeat":false,"onDemand":null,"prepaidBalanceCents":0,"wouldRefuseSend":false,"grokPlanLabel":"Grok Bot Plan","unifiedPlanName":"Super","readForTeamId":null},"readAtMs":1797838463219},"expiresAtMs":1797924863955}}"#;

    #[test]
    fn reads_the_weekly_meter() {
        let r = parse(SAMPLE).unwrap();
        assert_eq!(r.session_id, "grok:plan");
        let w = &r.windows[0];
        assert_eq!(w.window, WINDOW);
        assert!((w.used_percentage - 3.7007).abs() < 0.001);
        assert!(w.resets_at.as_deref().unwrap().starts_with("2026-12-24T"));
        assert!(w.observed_at.as_deref().unwrap().starts_with("2026-12-21T"));
        assert!(parse(r#"{"value":{"kind":"absent"}}"#).is_none());
        assert!(parse(r#"{"value":{"kind":"present","reading":{"usage":{"percentUsed":140}}}}"#).is_none());
    }

    #[test]
    fn finds_only_the_usage_file_by_its_key() {
        // real names from the client's PC
        assert_eq!(base32_name("onqw4zbomnwgszlooqxhg3djmnss4ztjojzxillsovxc4zdfozuwgzjnn5xge33bojsgkza").as_deref(), Some("sand.client.slice.first-run.device-onboarded"));
        let d = tempfile::tempdir().unwrap();
        let enc = |s: &str| {
            const A: &[u8] = b"abcdefghijklmnopqrstuvwxyz234567";
            let (mut bits, mut n, mut out) = (0u64, 0u32, String::new());
            for b in s.bytes() {
                bits = (bits << 8) | b as u64;
                n += 8;
                while n >= 5 {
                    n -= 5;
                    out.push(A[((bits >> n) & 31) as usize] as char);
                }
            }
            if n > 0 {
                out.push(A[((bits << (5 - n)) & 31) as usize] as char);
            }
            out
        };
        std::fs::write(d.path().join(format!("{}.blob", enc("sand.client.slice.account.grok%7Cuser_1.transcript.replicas.x"))), "{}").unwrap();
        assert_eq!(usage_file(d.path()), None);
        let f = d.path().join(format!("{}.blob", enc("sand.client.slice.account.grok%7Cuser_1.weekly-usage.cache")));
        std::fs::write(&f, SAMPLE).unwrap();
        assert_eq!(usage_file(d.path()), Some(f));
    }
}
