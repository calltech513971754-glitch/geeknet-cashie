//! Accounts that were signed in on this computer and are not any more (owner's request 2026-12-29: a notice each time,
//! with a button that connects again).
//!
//! A *place* is where a tool keeps one sign-in: a Claude Code folder, Codex, Antigravity. Only a tool's own answer
//! changes anything: a check that failed or was skipped says nothing about the account. Kept in `settings`, on this
//! computer only.

use crate::store::{now, Result, Store};
use serde::{Deserialize, Serialize};

const KEY: &str = "account_watch";
/// Accounts he asked not to hear about, by [`Watched::who`].
const IGNORED: &str = "account_watch_ignored";
/// Antigravity never says "signed out", it only names who is signed in. An old answer is no proof that the account is
/// still connected somewhere else.
const FRESH: chrono::Duration = chrono::Duration::hours(24);
const MAX: usize = 60;
/// A folder can be unreadable for a moment, and what was found is remembered for some minutes.
const GONE: chrono::Duration = chrono::Duration::minutes(10);

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    SignedIn { account_id: Option<String>, email: Option<String> },
    SignedOut,
    /// the tool did not answer
    Unknown,
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
pub struct Watched {
    pub provider: String,
    pub place: String,
    #[serde(default)]
    pub account_id: Option<String>,
    #[serde(default)]
    pub email: Option<String>,
    pub connected: bool,
    /// When it was found signed out.
    #[serde(default)]
    pub lost_at: Option<String>,
    /// The account that is signed in at the same place now.
    #[serde(default)]
    pub replaced_by: Option<String>,
    /// He saw the notice and closed it. Cleared when the account connects again.
    #[serde(default)]
    pub seen: bool,
    /// The last time the tool named this account here (kept to about 10 minutes).
    #[serde(default)]
    pub confirmed_at: Option<String>,
    /// Since when its place is not there, round after round. After [`GONE`] the sign-in is gone.
    #[serde(default)]
    pub missing_since: Option<String>,
}

fn who(provider: &str, name: &str) -> String {
    format!("{provider}|{}", name.trim().to_lowercase())
}

fn time(s: &Option<String>) -> Option<chrono::DateTime<chrono::Utc>> {
    s.as_deref().and_then(|t| chrono::DateTime::parse_from_rfc3339(t).ok()).map(|t| t.with_timezone(&chrono::Utc))
}

impl Watched {
    fn is(&self, account_id: Option<&str>, email: Option<&str>) -> bool {
        // one person can have two workspaces, each with an id of its own, under one e-mail: the sign-in is the same
        matches!((self.email.as_deref(), email), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b)) || matches!((&self.account_id, account_id), (Some(a), Some(b)) if a == b)
    }
    fn who(&self) -> String {
        who(&self.provider, self.email.as_deref().or(self.account_id.as_deref()).unwrap_or(""))
    }
    /// Stable name of the account for the screen and for "seen".
    pub fn key(&self) -> String {
        format!("{}|{}|{}", self.provider, self.place, self.email.as_deref().or(self.account_id.as_deref()).unwrap_or("").to_lowercase())
    }
}

impl Store {
    pub fn watched_accounts(&self) -> Result<Vec<Watched>> {
        Ok(self.get_setting(KEY)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    /// The answers of one round. `whole` = every place of the provider was asked, so a place that is not among them is
    /// gone. Returns the accounts that were just found signed out.
    pub fn watch_accounts(&self, provider: &str, answers: &[(String, Answer)], whole: bool) -> Result<Vec<Watched>> {
        let before = self.watched_accounts()?;
        let mut all = before.clone();
        let mut gone = vec![];
        for w in all.iter_mut().filter(|w| whole && w.provider == provider && w.connected) {
            if answers.iter().any(|(p, _)| *p == w.place) {
                w.missing_since = None;
            } else if let Some(t) = time(&w.missing_since) {
                if chrono::Utc::now() - t >= GONE {
                    gone.push((w.place.clone(), Answer::SignedOut));
                }
            } else {
                w.missing_since = Some(now());
            }
        }
        let answers = &[answers, &gone].concat();
        let told: Vec<String> = self.lost_accounts()?.iter().map(Watched::who).collect();
        for (place, answer) in answers {
            // a place that is still marked as lost means that the account did not come back since: closed once is closed
            let closed: Vec<String> = all.iter().filter(|w| !w.connected && w.seen).map(Watched::who).collect();
            for w in all.iter_mut().filter(|w| w.provider == provider && w.place == *place && w.connected) {
                let by = match answer {
                    Answer::Unknown => continue,
                    Answer::SignedOut => None,
                    Answer::SignedIn { account_id, email } => {
                        if w.is(account_id.as_deref(), email.as_deref()) {
                            continue;
                        }
                        // the tool named neither: it is signed in, and by whom is not known
                        if account_id.is_none() && email.is_none() {
                            continue;
                        }
                        email.clone().or_else(|| account_id.clone())
                    }
                };
                w.connected = false;
                w.lost_at = Some(now());
                w.replaced_by = by;
                w.seen = closed.contains(&w.who());
            }
        }
        for (place, answer) in answers {
            let Answer::SignedIn { account_id, email } = answer else { continue };
            if account_id.is_none() && email.is_none() {
                continue;
            }
            // connected at any place = connected: the notices about its other places are over
            all.retain(|w| !(w.provider == provider && w.place != *place && !w.connected && w.is(account_id.as_deref(), email.as_deref())));
            match all.iter_mut().find(|w| w.provider == provider && w.place == *place && w.is(account_id.as_deref(), email.as_deref())) {
                Some(w) => {
                    *w = Watched {
                        provider: provider.into(),
                        place: place.clone(),
                        account_id: account_id.clone().or(w.account_id.take()),
                        email: email.clone().or(w.email.take()),
                        connected: true,
                        confirmed_at: match time(&w.confirmed_at) {
                            Some(t) if w.connected && chrono::Utc::now() - t < chrono::Duration::minutes(10) => w.confirmed_at.take(),
                            _ => Some(now()),
                        },
                        ..Default::default()
                    }
                }
                None => all.push(Watched { provider: provider.into(), place: place.clone(), account_id: account_id.clone(), email: email.clone(), connected: true, confirmed_at: Some(now()), ..Default::default() }),
            }
        }
        if all.len() > MAX {
            all.sort_by_key(|w| (!w.connected, std::cmp::Reverse(w.lost_at.clone())));
            all.truncate(MAX);
        }
        if all != before {
            self.set_setting(KEY, &serde_json::to_string(&all)?)?;
        }
        let mut lost = self.lost_accounts()?;
        lost.retain(|w| !told.contains(&w.who()));
        Ok(lost)
    }

    /// Signed-out accounts he was not told about yet, or did not close. Each account once, also when it was lost at two places.
    pub fn lost_accounts(&self) -> Result<Vec<Watched>> {
        let (all, ignored) = (self.watched_accounts()?, self.ignored_accounts()?);
        let live = |w: &Watched| {
            let since = time(&w.lost_at).map(|t| t - FRESH);
            all.iter().any(|x| x.connected && x.provider == w.provider && x.is(w.account_id.as_deref(), w.email.as_deref()) && (since.is_none() || time(&x.confirmed_at) >= since))
        };
        let mut out: Vec<Watched> = vec![];
        for w in all.iter().filter(|w| !w.connected && !w.seen && !live(w) && !ignored.contains(&w.who())) {
            if !out.iter().any(|x| x.who() == w.who()) {
                out.push(w.clone());
            }
        }
        Ok(out)
    }

    fn ignored_accounts(&self) -> Result<Vec<String>> {
        Ok(self.get_setting(IGNORED)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    fn set_ignored(&self, name: String, on: bool) -> Result<()> {
        let mut v = self.ignored_accounts()?;
        v.retain(|x| *x != name);
        if on {
            v.push(name);
        }
        self.set_setting(IGNORED, &serde_json::to_string(&v)?)
    }

    /// He connected it from the app himself: it is followed again.
    pub fn follow_account(&self, provider: &str, email: &str) -> Result<()> {
        self.set_ignored(who(provider, email), false)
    }

    /// The place is not followed any more, by his choice: that is not an account that got lost.
    pub fn forget_place(&self, place: &str) -> Result<()> {
        let all: Vec<Watched> = self.watched_accounts()?.into_iter().filter(|w| w.place != place).collect();
        self.set_setting(KEY, &serde_json::to_string(&all)?)
    }

    /// He closed the notice (`forget` = he doesn't want this account followed any more).
    pub fn lost_account_seen(&self, key: &str, forget: bool) -> Result<()> {
        let mut all = self.watched_accounts()?;
        let Some(name) = all.iter().find(|w| !w.connected && w.key() == key).map(Watched::who) else { return Ok(()) };
        if forget {
            self.set_ignored(name.clone(), true)?;
            all.retain(|w| w.connected || w.who() != name);
        }
        for w in all.iter_mut().filter(|w| !w.connected && w.who() == name) {
            w.seen = true;
        }
        self.set_setting(KEY, &serde_json::to_string(&all)?)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn who(email: &str) -> Answer {
        Answer::SignedIn { account_id: None, email: Some(email.into()) }
    }
    fn round(s: &Store, a: Answer, b: Answer) -> Vec<Option<String>> {
        s.watch_accounts("anthropic", &[("A".into(), a), ("B".into(), b)], true).unwrap().into_iter().map(|w| w.email).collect()
    }

    #[test]
    fn a_notice_each_time_and_only_on_a_real_answer() {
        let s = Store::open_in_memory().unwrap();
        assert!(round(&s, who("a@x.co"), who("b@x.co")).is_empty());
        assert!(round(&s, who("A@x.co"), Answer::Unknown).is_empty(), "a failed check says nothing");
        assert_eq!(round(&s, who("a@x.co"), Answer::SignedOut), [Some("b@x.co".into())]);
        assert!(round(&s, who("a@x.co"), Answer::SignedOut).is_empty(), "told once");
        let l = s.lost_accounts().unwrap();
        assert_eq!((l.len(), l[0].place.as_str()), (1, "B"));
        s.lost_account_seen(&l[0].key(), false).unwrap();
        assert!(s.lost_accounts().unwrap().is_empty());
        assert!(round(&s, who("a@x.co"), who("b@x.co")).is_empty());
        assert_eq!(round(&s, who("a@x.co"), Answer::SignedOut), [Some("b@x.co".into())], "told again the next time");
        s.lost_account_seen(&s.lost_accounts().unwrap()[0].key(), true).unwrap();
        assert_eq!(s.watched_accounts().unwrap().len(), 1);
    }

    #[test]
    fn another_account_took_the_place() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), Answer::SignedOut);
        assert_eq!(round(&s, who("b@x.co"), Answer::SignedOut), [Some("a@x.co".into())]);
        let l = s.lost_accounts().unwrap();
        assert_eq!(l[0].replaced_by.as_deref(), Some("b@x.co"));
        // it came back in the other folder: nothing to tell any more
        assert!(round(&s, who("b@x.co"), who("a@x.co")).is_empty());
        assert!(s.lost_accounts().unwrap().is_empty());
        // moved between folders in one round: never lost
        assert!(round(&s, who("a@x.co"), who("b@x.co")).is_empty());
        assert!(s.lost_accounts().unwrap().is_empty());
    }

    /// As if the time passed since the last round.
    fn wait(s: &Store, minutes: i64) {
        let mut all = s.watched_accounts().unwrap();
        for w in &mut all {
            w.missing_since = time(&w.missing_since).map(|t| (t - chrono::Duration::minutes(minutes)).to_rfc3339());
        }
        s.set_setting(KEY, &serde_json::to_string(&all).unwrap()).unwrap();
    }

    #[test]
    fn a_folder_that_is_gone_does_not_hide_a_lost_account() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), who("a@x.co"));
        let only_a = |a: Answer| s.watch_accounts("anthropic", &[("A".into(), a)], true).unwrap().len();
        assert_eq!(only_a(who("a@x.co")), 0);
        wait(&s, 11);
        assert_eq!(only_a(who("a@x.co")), 0, "still connected in A");
        assert_eq!(only_a(Answer::SignedOut), 1);
        assert_eq!(s.lost_accounts().unwrap().len(), 1, "one account, one notice, also from two places");
        s.lost_account_seen(&s.lost_accounts().unwrap()[0].key(), false).unwrap();
        assert!(s.lost_accounts().unwrap().is_empty());
        // the only folder disappears: two rounds one after the other say nothing yet
        round(&s, who("a@x.co"), Answer::SignedOut);
        let none = || s.watch_accounts("anthropic", &[], true).unwrap().len();
        assert_eq!((none(), none()), (0, 0));
        wait(&s, 11);
        assert_eq!((none(), none()), (1, 0));
    }

    #[test]
    fn closed_once_stays_closed_when_its_second_place_goes_too() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), who("a@x.co"));
        // a list saved before the times were kept
        s.set_setting(KEY, &s.get_setting(KEY).unwrap().unwrap().replace("confirmed_at", "older")).unwrap();
        let only_a = |a: Answer| s.watch_accounts("anthropic", &[("A".into(), a)], true).unwrap().len();
        assert_eq!(only_a(Answer::SignedOut), 1);
        s.lost_account_seen(&s.lost_accounts().unwrap()[0].key(), false).unwrap();
        wait(&s, 11);
        assert_eq!(only_a(Answer::SignedOut), 0);
        assert!(s.lost_accounts().unwrap().is_empty());
        assert_eq!(only_a(who("a@x.co")), 0);
        assert_eq!(only_a(Answer::SignedOut), 1, "it came back and was lost again");
    }

    #[test]
    fn an_old_answer_of_another_place_is_no_proof() {
        let s = Store::open_in_memory().unwrap();
        let say = |place: &str, e: &str| s.watch_accounts("google", &[(place.into(), who(e))], false).unwrap();
        say("agy", "a@x.co");
        say("antigravity", "a@x.co");
        let mut all = s.watched_accounts().unwrap();
        all[0].confirmed_at = Some((chrono::Utc::now() - chrono::Duration::days(3)).to_rfc3339());
        s.set_setting(KEY, &serde_json::to_string(&all).unwrap()).unwrap();
        say("antigravity", "b@x.co");
        assert_eq!(s.lost_accounts().unwrap().len(), 1);
        say("agy", "a@x.co");
        assert!(s.lost_accounts().unwrap().is_empty(), "the other program was just seen with it");
    }

    #[test]
    fn two_workspaces_of_one_email_are_one_sign_in() {
        let s = Store::open_in_memory().unwrap();
        let ws = |id: &str| [("codex".to_string(), Answer::SignedIn { account_id: Some(id.into()), email: Some("me@x.co".into()) })];
        s.watch_accounts("openai", &ws("w1"), true).unwrap();
        assert!(s.watch_accounts("openai", &ws("w2"), true).unwrap().is_empty());
        assert!(s.lost_accounts().unwrap().is_empty());
    }

    #[test]
    fn not_followed_stays_not_followed_until_he_connects_it() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), who("b@x.co"));
        round(&s, Answer::SignedOut, who("b@x.co"));
        s.lost_account_seen(&s.lost_accounts().unwrap()[0].key(), true).unwrap();
        round(&s, who("A@x.co"), who("b@x.co"));
        round(&s, who("b@x.co"), who("b@x.co"));
        assert!(s.lost_accounts().unwrap().is_empty());
        s.follow_account("anthropic", "a@x.co").unwrap();
        assert_eq!(s.lost_accounts().unwrap().len(), 1);
    }

    #[test]
    fn an_answer_without_a_name_loses_nobody() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), Answer::SignedOut);
        assert!(round(&s, Answer::SignedIn { account_id: None, email: None }, Answer::SignedOut).is_empty());
        assert!(s.watched_accounts().unwrap()[0].connected);
    }
}
