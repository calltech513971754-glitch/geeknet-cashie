//! Accounts that were signed in on this computer and are not any more (owner's request 2026-12-29: a notice each time,
//! with a button that connects again).
//!
//! A *place* is where a tool keeps one sign-in: a Claude Code folder, Codex, Antigravity. Only a tool's own answer
//! changes anything: a check that failed or was skipped says nothing about the account. Kept in `settings`, on this
//! computer only.

use crate::store::{now, Result, Store};
use serde::{Deserialize, Serialize};

const KEY: &str = "account_watch";
const MAX: usize = 60;

#[derive(Debug, Clone, PartialEq)]
pub enum Answer {
    SignedIn { account_id: Option<String>, email: Option<String> },
    SignedOut,
    /// the tool did not answer
    Unknown,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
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
}

impl Watched {
    fn is(&self, account_id: Option<&str>, email: Option<&str>) -> bool {
        match (&self.account_id, account_id) {
            (Some(a), Some(b)) => a == b,
            _ => matches!((self.email.as_deref(), email), (Some(a), Some(b)) if a.eq_ignore_ascii_case(b)),
        }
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

    /// The answers of one round over every place of a provider. Returns the accounts that were just found signed out.
    pub fn watch_accounts(&self, provider: &str, answers: &[(String, Answer)]) -> Result<Vec<Watched>> {
        let before = self.watched_accounts()?;
        let mut all = before.clone();
        let signed_in_somewhere = |w: &Watched| answers.iter().any(|(_, a)| matches!(a, Answer::SignedIn { account_id, email } if w.is(account_id.as_deref(), email.as_deref())));
        let mut lost = vec![];
        for (place, answer) in answers {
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
                w.seen = false;
                if !signed_in_somewhere(w) {
                    lost.push(w.clone());
                }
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
                        lost_at: None,
                        replaced_by: None,
                        seen: false,
                    }
                }
                None => all.push(Watched { provider: provider.into(), place: place.clone(), account_id: account_id.clone(), email: email.clone(), connected: true, lost_at: None, replaced_by: None, seen: false }),
            }
        }
        if all.len() > MAX {
            all.sort_by_key(|w| (!w.connected, std::cmp::Reverse(w.lost_at.clone())));
            all.truncate(MAX);
        }
        if all != before {
            self.set_setting(KEY, &serde_json::to_string(&all)?)?;
        }
        Ok(lost)
    }

    /// Signed-out accounts he was not told about yet, or did not close.
    pub fn lost_accounts(&self) -> Result<Vec<Watched>> {
        let all = self.watched_accounts()?;
        let live = |w: &Watched| all.iter().any(|x| x.connected && x.provider == w.provider && x.is(w.account_id.as_deref(), w.email.as_deref()));
        Ok(all.iter().filter(|w| !w.connected && !w.seen && !live(w)).cloned().collect())
    }

    /// The place is not followed any more, by his choice: that is not an account that got lost.
    pub fn forget_place(&self, place: &str) -> Result<()> {
        let all: Vec<Watched> = self.watched_accounts()?.into_iter().filter(|w| w.place != place).collect();
        self.set_setting(KEY, &serde_json::to_string(&all)?)
    }

    /// He closed the notice (`forget` = he doesn't want this account followed any more).
    pub fn lost_account_seen(&self, key: &str, forget: bool) -> Result<()> {
        let mut all = self.watched_accounts()?;
        if forget {
            all.retain(|w| w.connected || w.key() != key);
        }
        for w in all.iter_mut().filter(|w| !w.connected && w.key() == key) {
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
        s.watch_accounts("anthropic", &[("A".into(), a), ("B".into(), b)]).unwrap().into_iter().map(|w| w.email).collect()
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

    #[test]
    fn an_answer_without_a_name_loses_nobody() {
        let s = Store::open_in_memory().unwrap();
        round(&s, who("a@x.co"), Answer::SignedOut);
        assert!(round(&s, Answer::SignedIn { account_id: None, email: None }, Answer::SignedOut).is_empty());
        assert!(s.watched_accounts().unwrap()[0].connected);
    }
}
