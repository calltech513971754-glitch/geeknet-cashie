//! News and offers of the AI makers (quota resets, bonus usage, free periods, discounts).
//!
//! - The list is a small public JSON file. A copy ships with the app, so the tab works offline and
//!   before the first fetch; a fetched list replaces it when it is newer.
//! - The file is data from outside: every entry is validated (length, kind, dates, https link on a
//!   plain host name) and a bad entry is skipped. A file that cannot be read keeps the last good list.
//! - The owner's answer (seen / dismissed) is stored per offer id in this computer's own database
//!   (`settings`, no migration), so an answered offer never pops up again.
//! - Nothing about the person or the computer is sent: the app only downloads the file.

use crate::store::{Result, Store, StoreError};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use std::collections::{BTreeMap, HashSet};

/// Read-only public address of the list. No key: whoever has the address can read it, nobody can write there.
pub const FEED_URL: &str = "https://geeknet-offers.calltech513971754.workers.dev/offers.json";
pub const MAX_FEED_BYTES: usize = 256 * 1024;
const MAX_OFFERS: usize = 60;
/// An offer without a published end stops popping up after this many days (it stays in the tab).
const OPEN_ENDED_POPUP_DAYS: i64 = 14;

const BUNDLED: &str = include_str!("../offers.json");
const KEY_FEED: &str = "offers_feed";
const KEY_ANSWERS: &str = "offers_answers";
const KEY_ANNOUNCED: &str = "offers_announced";
const KEY_POPUP: &str = "offers_popup";
const KEY_CHECKED: &str = "offers_last_check";
const KEY_ERROR: &str = "offers_last_error";

/// One text in the app's three languages.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Text {
    pub he: String,
    pub en: String,
    pub ar: String,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Kind {
    Reset,
    Bonus,
    Free,
    Discount,
    /// news only: shown in the tab, never as a pop-up
    News,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Offer {
    pub id: String,
    /// product name as its maker writes it, e.g. "Claude"
    pub maker: String,
    /// anthropic / openai / google / xai, or none for another maker
    #[serde(default)]
    pub provider: Option<String>,
    pub kind: Kind,
    pub published_at: DateTime<Utc>,
    /// none = the maker published no end
    #[serde(default)]
    pub ends_at: Option<DateTime<Utc>>,
    /// false = only the day was published; `ends_at` is then the end of that day
    #[serde(default = "yes")]
    pub ends_exact: bool,
    /// true = read at the maker's own page
    pub confirmed: bool,
    pub url: String,
    pub title: Text,
    pub what: Text,
    pub who: Text,
    pub todo: Text,
}

fn yes() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct Feed {
    pub updated_at: DateTime<Utc>,
    pub offers: Vec<Offer>,
}

#[derive(Debug, Clone, Copy, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Answer {
    Seen,
    Dismissed,
}

#[derive(Debug, Clone, Serialize)]
pub struct OfferView {
    #[serde(flatten)]
    pub offer: Offer,
    pub host: String,
    pub ended: bool,
    pub answer: Option<Answer>,
    /// waits for the owner's answer in the pop-up
    pub pending: bool,
}

#[derive(Debug, Clone, Serialize)]
pub struct OffersState {
    pub offers: Vec<OfferView>,
    pub updated_at: DateTime<Utc>,
    pub last_check: Option<String>,
    pub last_error: Option<String>,
    pub popup_on: bool,
}

/// Host of a link we may open, or `None`. Only https, a plain ASCII host name with a dot (no user
/// name, port, IP address or look-alike letters) and no spaces, quotes or control characters.
pub fn link_host(url: &str) -> Option<String> {
    if url.len() > 400 || !url.bytes().all(|b| b.is_ascii_graphic() && !matches!(b, b'"' | b'\'' | b'<' | b'>' | b'\\' | b'^' | b'`' | b'|')) {
        return None;
    }
    let rest = url.strip_prefix("https://")?;
    let host = rest.split(['/', '?', '#']).next().unwrap_or("");
    let label_ok = |l: &str| !l.is_empty() && l.len() <= 63 && !l.starts_with('-') && !l.ends_with('-') && !l.starts_with("xn--") && l.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-');
    let labels: Vec<&str> = host.split('.').collect();
    let tld_ok = labels.last().is_some_and(|t| t.len() >= 2 && t.bytes().all(|b| b.is_ascii_lowercase()));
    (labels.len() >= 2 && tld_ok && labels.iter().all(|l| label_ok(l))).then(|| host.to_string())
}

fn text_ok(t: &Text, max: usize) -> bool {
    [&t.he, &t.en, &t.ar].iter().all(|s| !s.trim().is_empty() && s.chars().count() <= max && !s.chars().any(|c| c.is_control()))
}

fn offer_ok(o: &Offer) -> bool {
    (3..=80).contains(&o.id.len())
        && o.id.bytes().all(|b| b.is_ascii_lowercase() || b.is_ascii_digit() || b == b'-')
        && !o.maker.trim().is_empty()
        && o.maker.chars().count() <= 40
        && !o.maker.chars().any(|c| c.is_control())
        && link_host(&o.url).is_some()
        && text_ok(&o.title, 90)
        && text_ok(&o.what, 240)
        && text_ok(&o.who, 200)
        && text_ok(&o.todo, 240)
}

/// Read a list. Bad entries and repeated ids are skipped; a file that is not a list is an error.
pub fn parse_feed(json: &str) -> Result<Feed> {
    #[derive(Deserialize)]
    struct Raw {
        updated_at: DateTime<Utc>,
        offers: Vec<serde_json::Value>,
    }
    if json.len() > MAX_FEED_BYTES {
        return Err(StoreError::Invalid("offers list is too large".into()));
    }
    let raw: Raw = serde_json::from_str(json.trim_start_matches('\u{feff}'))?;
    let mut ids = HashSet::new();
    let offers = raw
        .offers
        .into_iter()
        .filter_map(|v| serde_json::from_value::<Offer>(v).ok())
        .filter(|o| offer_ok(o) && ids.insert(o.id.clone()))
        .take(MAX_OFFERS)
        .collect();
    Ok(Feed { updated_at: raw.updated_at, offers })
}

pub fn bundled() -> Feed {
    parse_feed(BUNDLED).expect("the list that ships with the app is valid")
}

fn pops_up(o: &Offer, now: DateTime<Utc>) -> bool {
    o.kind != Kind::News
        && match o.ends_at {
            Some(e) => e > now,
            None => now - o.published_at < Duration::days(OPEN_ENDED_POPUP_DAYS),
        }
}

impl Store {
    fn offers_feed(&self) -> Result<Feed> {
        let own = bundled();
        let got = self.get_setting(KEY_FEED)?.and_then(|s| parse_feed(&s).ok());
        Ok(match got {
            Some(f) if f.updated_at >= own.updated_at => f,
            _ => own,
        })
    }

    fn offers_map<T: serde::de::DeserializeOwned + Default>(&self, key: &str) -> Result<T> {
        Ok(self.get_setting(key)?.and_then(|s| serde_json::from_str(&s).ok()).unwrap_or_default())
    }

    /// Keep a downloaded list. Returns an error (and keeps the last good list) when it cannot be read.
    pub fn save_offers_feed(&self, json: &str) -> Result<()> {
        let feed = parse_feed(json)?;
        // an older copy (a cache on the way) never replaces a newer list
        if feed.updated_at >= self.offers_feed()?.updated_at {
            self.set_setting(KEY_FEED, &serde_json::to_string(&feed)?)?;
        }
        Ok(())
    }

    pub fn note_offers_check(&self, now: DateTime<Utc>, error: Option<&str>) -> Result<()> {
        self.set_setting(KEY_CHECKED, &now.to_rfc3339())?;
        self.set_setting(KEY_ERROR, error.unwrap_or(""))
    }

    /// Everything the tab and the pop-up show: waiting offers first, then open ones by their end, ended last.
    pub fn offers_state(&self, now: DateTime<Utc>) -> Result<OffersState> {
        let feed = self.offers_feed()?;
        let answers: BTreeMap<String, Answer> = self.offers_map(KEY_ANSWERS)?;
        let mut offers: Vec<OfferView> = feed
            .offers
            .into_iter()
            .map(|o| {
                let answer = answers.get(&o.id).copied();
                OfferView {
                    host: link_host(&o.url).unwrap_or_default(),
                    ended: o.ends_at.is_some_and(|e| e <= now),
                    pending: answer.is_none() && pops_up(&o, now),
                    answer,
                    offer: o,
                }
            })
            .collect();
        let far = DateTime::<Utc>::MAX_UTC;
        offers.sort_by_key(|o| (o.ended, o.offer.kind == Kind::News, if o.ended { far } else { o.offer.ends_at.unwrap_or(far) }, std::cmp::Reverse(o.offer.published_at)));
        Ok(OffersState {
            offers,
            updated_at: feed.updated_at,
            last_check: self.get_setting(KEY_CHECKED)?,
            last_error: self.get_setting(KEY_ERROR)?.filter(|e| !e.is_empty()),
            popup_on: self.offers_popup_on()?,
        })
    }

    pub fn offers_popup_on(&self) -> Result<bool> {
        Ok(self.get_setting(KEY_POPUP)?.as_deref() != Some("0"))
    }

    pub fn set_offers_popup(&self, on: bool) -> Result<()> {
        self.set_setting(KEY_POPUP, if on { "1" } else { "0" })
    }

    /// Remember the owner's answer. Unknown ids are refused, so the page cannot store free text.
    pub fn answer_offers(&self, ids: &[String], answer: Answer) -> Result<()> {
        let known: HashSet<String> = self.offers_feed()?.offers.into_iter().map(|o| o.id).collect();
        if let Some(bad) = ids.iter().find(|i| !known.contains(*i)) {
            return Err(StoreError::Invalid(format!("unknown offer {}", bad.chars().take(80).collect::<String>())));
        }
        let mut answers: BTreeMap<String, Answer> = self.offers_map(KEY_ANSWERS)?;
        for id in ids {
            answers.insert(id.clone(), answer);
        }
        self.set_setting(KEY_ANSWERS, &serde_json::to_string(&answers)?)
    }

    /// True once per new waiting offer: the app then brings its window up, a single time.
    pub fn take_new_offers(&self, now: DateTime<Utc>) -> Result<bool> {
        let st = self.offers_state(now)?;
        if !st.popup_on {
            return Ok(false);
        }
        let mut told: HashSet<String> = self.offers_map::<Vec<String>>(KEY_ANNOUNCED)?.into_iter().collect();
        let before = told.len();
        told.extend(st.offers.into_iter().filter(|o| o.pending).map(|o| o.offer.id));
        if told.len() == before {
            return Ok(false);
        }
        let mut list: Vec<String> = told.into_iter().collect();
        list.sort();
        self.set_setting(KEY_ANNOUNCED, &serde_json::to_string(&list)?)?;
        Ok(true)
    }

    /// The checked link of one offer, looked up by id (a link is never taken from the page).
    pub fn offer_link(&self, id: &str) -> Result<Option<String>> {
        Ok(self.offers_feed()?.offers.into_iter().find(|o| o.id == id).map(|o| o.url).filter(|u| link_host(u).is_some()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn at(s: &str) -> DateTime<Utc> {
        s.parse().unwrap()
    }
    fn offer(id: &str, ends: Option<&str>, kind: &str) -> serde_json::Value {
        let t = json!({ "he": "א", "en": "a", "ar": "ا" });
        json!({ "id": id, "maker": "Claude", "provider": "anthropic", "kind": kind, "published_at": "2027-02-01T08:00:00Z", "ends_at": ends,
                "confirmed": true, "url": "https://support.claude.com/en/articles/1", "title": t, "what": t, "who": t, "todo": t })
    }
    fn feed(updated: &str, offers: Vec<serde_json::Value>) -> String {
        json!({ "updated_at": updated, "offers": offers }).to_string()
    }

    #[test]
    fn the_bundled_list_loses_no_entry() {
        let raw: serde_json::Value = serde_json::from_str(BUNDLED).unwrap();
        assert_eq!(bundled().offers.len(), raw["offers"].as_array().unwrap().len(), "an entry was skipped as invalid");
    }

    #[test]
    fn only_plain_https_links() {
        assert_eq!(link_host("https://help.openai.com/en/articles/1-a?x=1#b").as_deref(), Some("help.openai.com"));
        for bad in [
            "http://openai.com/", "javascript:alert(1)", "file:///c:/x", "https://openai.com@evil.com/", "https://openai.com:8443/", "https://127.0.0.1/", "https://localhost/",
            "https://xn--penai-3ye.com/", "https://оpenai.com/", "https://openai.com/a b", "https://openai.com/\"&calc", "HTTPS://openai.com/", "https:///x", "https://.com/", "",
        ] {
            assert_eq!(link_host(bad), None, "{bad}");
        }
    }

    #[test]
    fn bad_entries_are_skipped_and_a_bad_file_keeps_the_last_list() {
        let s = Store::open_in_memory().unwrap();
        let mut evil = offer("evil-link", None, "free");
        evil["url"] = json!("http://example.com/");
        let mut no_arabic = offer("no-arabic", None, "free");
        no_arabic["title"]["ar"] = json!(" ");
        let mut unknown_kind = offer("unknown-kind", None, "free");
        unknown_kind["kind"] = json!("lottery");
        s.save_offers_feed(&feed("2027-02-02T00:00:00Z", vec![offer("good-one", None, "free"), offer("good-one", None, "free"), evil, no_arabic, unknown_kind, json!(5)])).unwrap();
        let ids = |s: &Store| s.offers_state(at("2027-02-02T00:00:00Z")).unwrap().offers.into_iter().map(|o| o.offer.id).collect::<Vec<_>>();
        assert_eq!(ids(&s), ["good-one"]);
        assert!(s.save_offers_feed("<html>").is_err());
        assert!(s.save_offers_feed(&"x".repeat(MAX_FEED_BYTES + 1)).is_err());
        s.save_offers_feed(&feed("2027-01-30T00:00:00Z", vec![])).unwrap();
        assert_eq!(ids(&s), ["good-one"], "an older copy does not replace the list");
        s.save_offers_feed(&feed("2027-02-03T00:00:00Z", vec![])).unwrap();
        assert!(ids(&s).is_empty(), "a newer empty list does");
    }

    #[test]
    fn an_answer_is_remembered_and_ended_offers_and_news_never_pop_up() {
        let s = Store::open_in_memory().unwrap();
        s.save_offers_feed(&feed(
            "2027-02-02T00:00:00Z",
            vec![offer("ended", Some("2027-02-02T10:00:00Z"), "reset"), offer("open-long", Some("2027-02-09T00:00:00Z"), "bonus"), offer("open-short", Some("2027-02-03T00:00:00Z"), "bonus"), offer("no-end", None, "free"), offer("news", None, "news")],
        ))
        .unwrap();
        let pending = |t: &str| s.offers_state(at(t)).unwrap().offers.into_iter().filter(|o| o.pending).map(|o| o.offer.id).collect::<Vec<_>>();
        assert_eq!(pending("2027-02-02T09:59:59Z"), ["ended", "open-short", "open-long", "no-end"]);
        assert_eq!(pending("2027-02-02T10:00:00Z"), ["open-short", "open-long", "no-end"], "the exact end counts as ended");
        s.answer_offers(&["open-short".into()], Answer::Seen).unwrap();
        s.answer_offers(&["no-end".into()], Answer::Dismissed).unwrap();
        assert_eq!(pending("2027-02-02T10:00:00Z"), ["open-long"]);
        assert!(s.answer_offers(&["never-heard-of".into()], Answer::Seen).is_err());
        // the same offers in a newer list stay answered
        s.save_offers_feed(&feed("2027-02-02T12:00:00Z", vec![offer("open-short", Some("2027-02-03T00:00:00Z"), "bonus"), offer("fresh", None, "free")])).unwrap();
        assert_eq!(pending("2027-02-02T12:00:00Z"), ["fresh"]);
        assert!(pending("2027-02-15T08:00:00Z").is_empty(), "no published end: stops after 14 days");
    }

    #[test]
    fn the_window_comes_up_once_per_new_offer_and_not_when_switched_off() {
        let s = Store::open_in_memory().unwrap();
        let now = at("2027-02-02T10:00:00Z");
        s.save_offers_feed(&feed("2027-02-02T00:00:00Z", vec![offer("one", None, "free")])).unwrap();
        s.set_offers_popup(false).unwrap();
        assert!(!s.take_new_offers(now).unwrap());
        s.set_offers_popup(true).unwrap();
        assert!(s.take_new_offers(now).unwrap());
        assert!(!s.take_new_offers(now).unwrap());
        s.save_offers_feed(&feed("2027-02-02T01:00:00Z", vec![offer("one", None, "free"), offer("two", None, "free")])).unwrap();
        assert!(s.take_new_offers(now).unwrap());
    }

    #[test]
    fn the_link_is_looked_up_by_id() {
        let s = Store::open_in_memory().unwrap();
        s.save_offers_feed(&feed("2027-02-02T00:00:00Z", vec![offer("one", None, "free")])).unwrap();
        assert_eq!(s.offer_link("one").unwrap().as_deref(), Some("https://support.claude.com/en/articles/1"));
        assert_eq!(s.offer_link("https://evil.example/").unwrap(), None);
    }
}
