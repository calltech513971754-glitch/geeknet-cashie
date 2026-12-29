//! A printed report on its way out: which file he approved, whom it goes to, and what is prepared for him.
//!
//! The app itself never sends. It prepares a WhatsApp chat or a mail draft, and the person presses send there. Sharing
//! works only for a file that he opened and approved, and the approval holds for exactly those bytes: a new export or a
//! changed file ends it. Addresses are not written to the audit log.

use crate::biz::local_date;
use crate::report::ReportRow;
use crate::store::{now, Result, Store, StoreError};
use base64::Engine;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::path::{Path, PathBuf};

fn no<T>(text: &str) -> Result<T> {
    Err(StoreError::Invalid(text.into()))
}

pub fn sha256(bytes: &[u8]) -> String {
    hex::encode(Sha256::digest(bytes))
}

// ---------------------------------------------------------------- the file

/// Name of a report's files without the ending. Built from the row and cleaned, never read from the stored path.
pub fn file_stem(r: &ReportRow) -> String {
    let number: String = r.number.chars().filter(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
    let kind = match (r.format >= crate::report::FORMAT, r.kind.as_str()) {
        (true, "summary") => "",
        (true, _) => "-internal",
        (false, "full") => "-full",
        (false, _) => "-summary",
    };
    format!("{number}-v{}{kind}", r.version)
}

/// The printed file of a report, only when it is a plain file that really lies in the reports folder (a link that leads
/// out of it is refused). Older versions printed the same name with the kind in it, so their files are found too.
pub fn report_file(dir: &Path, r: &ReportRow) -> Option<PathBuf> {
    let p = dir.join(format!("{}.pdf", file_stem(r)));
    let inside = p.canonicalize().ok()?.parent()? == dir.canonicalize().ok()?;
    (inside && p.symlink_metadata().ok()?.is_file()).then_some(p)
}

/// A copy of the bytes that were checked, in a new folder of its own. What is opened or handed over is this copy, so a
/// file that is replaced in the reports folder a moment later is never the one that goes out.
pub fn private_copy(dir: &Path, stem: &str, bytes: &[u8]) -> Result<PathBuf> {
    let io = |e: std::io::Error| StoreError::Invalid(format!("הקובץ לא הוכן: {e}"));
    let own = dir.join(uuid::Uuid::new_v4().simple().to_string());
    std::fs::create_dir_all(dir).and_then(|()| std::fs::create_dir(&own)).map_err(io)?;
    let path = own.join(format!("{stem}.pdf"));
    std::fs::write(&path, bytes).map_err(io)?;
    if sha256(&std::fs::read(&path).map_err(io)?) != sha256(bytes) {
        return no("הקובץ לא הוכן כמו שצריך. מנסים שוב.");
    }
    Ok(path)
}

/// How long a mail draft or a private copy stays: the person may still be about to send it.
pub const KEEP: std::time::Duration = std::time::Duration::from_secs(24 * 3600);

/// Removes mail drafts from the reports folder and private copies, once they are older than [`KEEP`]. Nothing else is
/// touched: a draft is a plain `GN-...eml` file, and a private copy is a folder with a name that `private_copy` gave.
pub fn clean_up(reports: &Path, copies: &Path, now: std::time::SystemTime) {
    let old = |e: &std::fs::DirEntry| e.metadata().and_then(|m| m.modified()).is_ok_and(|t| now.duration_since(t).is_ok_and(|age| age > KEEP));
    let list = |dir: &Path| std::fs::read_dir(dir).into_iter().flatten().flatten().filter(|e| old(e)).collect::<Vec<_>>();
    for e in list(reports) {
        let name = e.file_name().to_string_lossy().into_owned();
        if name.starts_with("GN-") && name.ends_with(".eml") && e.file_type().is_ok_and(|t| t.is_file()) {
            let _ = std::fs::remove_file(e.path());
        }
    }
    for e in list(copies) {
        let name = e.file_name().to_string_lossy().into_owned();
        // a copy that is still open in a program stays until the next time
        if name.len() == 32 && name.bytes().all(|b| b.is_ascii_hexdigit()) && e.file_type().is_ok_and(|t| t.is_dir()) {
            let _ = std::fs::remove_dir_all(e.path());
        }
    }
}

#[derive(Debug, Clone, Default, PartialEq, Serialize, Deserialize)]
struct Seen {
    /// The file he opened from the app.
    opened: Option<String>,
    /// The file he approved.
    approved: Option<String>,
    at: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct FileState {
    pub file: Option<String>,
    pub opened: bool,
    pub approved: bool,
}

fn key(id: i64) -> String {
    format!("report_file:{id}")
}

impl Store {
    fn seen(&self, id: i64) -> Result<Seen> {
        Ok(self.get_setting(&key(id))?.and_then(|v| serde_json::from_str(&v).ok()).unwrap_or_default())
    }

    /// A new export: what he approved before is another file.
    pub fn report_exported(&self, id: i64) -> Result<()> {
        self.conn.execute("DELETE FROM settings WHERE key=?1", [key(id)])?;
        Ok(())
    }

    pub fn report_opened(&self, id: i64, bytes: &[u8]) -> Result<()> {
        let mut s = self.seen(id)?;
        s.opened = Some(sha256(bytes));
        self.set_setting(&key(id), &serde_json::to_string(&s)?)
    }

    pub fn report_file_state(&self, id: i64, dir: &Path) -> Result<FileState> {
        let row = self.get_report(id)?;
        let Some(bytes) = report_file(dir, &row).and_then(|p| std::fs::read(p).ok()) else {
            return Ok(FileState { file: None, opened: false, approved: false });
        };
        let (sum, s) = (Some(sha256(&bytes)), self.seen(id)?);
        Ok(FileState { file: Some(format!("{}.pdf", file_stem(&row))), opened: s.opened == sum, approved: s.approved == sum })
    }

    pub fn approve_report_file(&self, id: i64, dir: &Path, actor: &str) -> Result<FileState> {
        let row = self.get_report(id)?;
        let Some(bytes) = report_file(dir, &row).and_then(|p| std::fs::read(p).ok()) else {
            return no("קובץ ה־PDF לא נמצא. צריך לשמור אותו שוב.");
        };
        let mut s = self.seen(id)?;
        let sum = sha256(&bytes);
        if s.opened.as_deref() != Some(&sum) {
            return no("קודם פותחים את ה־PDF ובודקים אותו, ואז מאשרים.");
        }
        s.approved = Some(sum.clone());
        s.at = Some(now());
        self.set_setting(&key(id), &serde_json::to_string(&s)?)?;
        self.audit(actor, "report_approve", &target(&row), "ok", Some(&sum[..12]))?;
        self.report_file_state(id, dir)
    }

    /// The bytes of the approved file, read once more now. Anything else is refused. There is no path in the answer on
    /// purpose: only these bytes were approved (see [`private_copy`]).
    pub fn approved_file(&self, id: i64, dir: &Path) -> Result<(ReportRow, Vec<u8>)> {
        let row = self.get_report(id)?;
        let Some(path) = report_file(dir, &row) else { return no("קובץ ה־PDF לא נמצא. צריך לשמור אותו שוב.") };
        let bytes = std::fs::read(&path).map_err(|e| StoreError::Invalid(e.to_string()))?;
        if self.seen(id)?.approved != Some(sha256(&bytes)) {
            return no("הקובץ עוד לא אושר, או שהשתנה אחרי האישור. פותחים אותו ומאשרים שוב.");
        }
        Ok((row, bytes))
    }

    /// Which version went to which channel. No phone and no address.
    pub fn report_shared(&self, row: &ReportRow, channel: &str, actor: &str) -> Result<()> {
        self.audit(actor, "report_share", &target(row), "prepared", Some(channel))
    }

    /// What the share window starts with.
    pub fn share_draft(&self, id: i64) -> Result<ShareDraft> {
        let row = self.get_report(id)?;
        let business = self.branding()?.business_name;
        let day = |d: &str| local_date(&format!("{d}T12:00:00Z"), chrono_tz::UTC).map_or_else(|| d.to_string(), |d| d.format("%d/%m/%Y").to_string());
        let period = format!("{} עד {}", day(&row.period_start), day(&row.period_end));
        let customer = row.for_customer();
        let contact = if customer { self.get_client(row.client_id)?.and_then(|c| c.contact).unwrap_or_default() } else { String::new() };
        let (subject, text) = if customer {
            (format!("סיכום עבודה, {period}"), format!("שלום,\nמצורף סיכום העבודה לתקופה {period}.\n\n{business}"))
        } else {
            let name = if row.format >= crate::report::FORMAT { "דוח פנימי" } else { "דוח" };
            (format!("{name} {}, {period}", row.number), format!("מצורף {name} {} לתקופה {period}.", row.number))
        };
        Ok(ShareDraft { customer, phone: find_phone(&contact), email: find_email(&contact), subject, text })
    }
}

fn target(r: &ReportRow) -> String {
    let version = match (r.for_customer(), r.format >= crate::report::FORMAT) {
        (true, _) => "customer",
        (_, true) => "internal",
        _ => "old",
    };
    format!("{} v{} {version}", r.number, r.version)
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ShareDraft {
    /// The customer's version. False = it may show costs and tools: no recipient is filled in, and he is asked again.
    pub customer: bool,
    pub phone: Option<String>,
    pub email: Option<String>,
    pub subject: String,
    pub text: String,
}

// ---------------------------------------------------------------- recipients

/// A phone number as WhatsApp wants it: digits with the country code. Israeli numbers may be written the local way.
pub fn whatsapp_number(s: &str) -> Result<String> {
    let t = s.trim();
    let strange = t.chars().any(|c| !(c.is_ascii_digit() || " -()./+\u{a0}\u{2010}\u{2011}\u{200e}\u{200f}\u{202a}\u{202c}\u{2066}\u{2069}".contains(c)));
    let digits: String = t.chars().filter(char::is_ascii_digit).collect();
    let bad = || no("מספר הטלפון לא תקין. לדוגמה: 050-1234567, או מספר מחו״ל עם + וקידומת המדינה.");
    if strange {
        return bad();
    }
    let abroad = t.contains('+') || digits.starts_with("00");
    let d = digits.trim_start_matches("00");
    let local = match (d.strip_prefix("972"), abroad) {
        // +972 (0)50-... is a common way to write it
        (Some(rest), _) => rest.strip_prefix('0').unwrap_or(rest),
        (None, true) => {
            let ok = (8..=15).contains(&d.len()) && !d.starts_with('0');
            return if ok { Ok(d.to_string()) } else { bad() };
        }
        (None, false) => match d.strip_prefix('0') {
            Some(rest) => rest,
            None => return bad(),
        },
    };
    let ok = match local.as_bytes().first() {
        Some(b'5' | b'7') => local.len() == 9,
        Some(b'2' | b'3' | b'4' | b'8' | b'9') => local.len() == 8,
        _ => false,
    };
    if ok {
        Ok(format!("972{local}"))
    } else {
        bad()
    }
}

/// The chat with the text in it. Without a number WhatsApp asks whom to send to.
pub fn whatsapp_url(phone: Option<&str>, text: &str) -> Result<String> {
    let mut url = format!("https://wa.me/{}?text=", phone.unwrap_or(""));
    for b in text.trim().replace("\r\n", "\n").bytes() {
        if b.is_ascii_alphanumeric() || b"-_.~".contains(&b) {
            url.push(b as char);
        } else {
            url.push_str(&format!("%{b:02X}"));
        }
    }
    // Windows opens an address of up to 2083 characters
    if url.len() > 2000 {
        return no("הטקסט ארוך מדי ל־WhatsApp. צריך לקצר אותו.");
    }
    Ok(url)
}

fn email_ok(s: &str) -> bool {
    regex::Regex::new(r"^[A-Za-z0-9._%+'-]{1,64}@[A-Za-z0-9-]{1,63}(\.[A-Za-z0-9-]{1,63})*\.[A-Za-z]{2,24}$").expect("fixed pattern").is_match(s)
}

/// One address or several, with a comma between them. Nothing else gets into the head of the draft.
pub fn recipients(s: &str) -> Result<Vec<String>> {
    let v: Vec<String> = s.split([',', ';']).map(str::trim).filter(|x| !x.is_empty()).map(String::from).collect();
    // the address itself stays out: an error can end up in a fault report
    match v.iter().position(|x| !email_ok(x)) {
        Some(_) if v.len() == 1 => no("כתובת המייל לא תקינה. לדוגמה: name@example.com"),
        Some(i) => no(&format!("כתובת מספר {} ברשימה לא תקינה.", i + 1)),
        None if v.len() > 10 => no("אפשר עד 10 כתובות."),
        None => Ok(v),
    }
}

fn find_phone(contact: &str) -> Option<String> {
    let re = regex::Regex::new(r"\+?[0-9][0-9 ()./-]{6,18}[0-9]").expect("fixed pattern");
    let found = re.find_iter(contact).map(|m| m.as_str()).find(|m| whatsapp_number(m).is_ok()).map(|m| m.trim().to_string());
    found
}

fn find_email(contact: &str) -> Option<String> {
    contact.split(|c: char| c.is_whitespace() || ",;<>()|/".contains(c)).map(|w| w.trim_matches([':', '.'])).find(|w| email_ok(w)).map(String::from)
}

// ---------------------------------------------------------------- the mail draft

fn b64(b: &[u8]) -> String {
    base64::engine::general_purpose::STANDARD.encode(b)
}

/// Base64 in lines of 76 characters.
fn wrapped(b: &[u8]) -> String {
    let t = b64(b);
    let mut o = String::with_capacity(t.len() + t.len() / 38 + 2);
    for (i, c) in t.chars().enumerate() {
        if i > 0 && i.is_multiple_of(76) {
            o.push_str("\r\n");
        }
        o.push(c);
    }
    o + "\r\n"
}

/// A subject in any language (RFC 2047): encoded words of whole characters, each short enough for a line.
fn encoded_subject(s: &str) -> String {
    let clean: String = s.chars().map(|c| if c.is_control() { ' ' } else { c }).take(200).collect();
    let mut words = vec![String::new()];
    for c in clean.trim().chars() {
        if words[words.len() - 1].len() + c.len_utf8() > 45 {
            words.push(String::new());
        }
        let last = words.len() - 1;
        words[last].push(c);
    }
    words.iter().map(|w| format!("=?UTF-8?B?{}?=", b64(w.as_bytes()))).collect::<Vec<_>>().join("\r\n ")
}

/// A draft (`X-Unsent: 1`) with the file attached. `file_name` is ours: letters, digits, '-' and '.'.
pub fn eml_draft(to: &[String], subject: &str, text: &str, file_name: &str, pdf: &[u8]) -> Vec<u8> {
    let name: String = file_name.chars().filter(|c| c.is_ascii_alphanumeric() || "-._".contains(*c)).collect();
    let text: String = text.replace("\r\n", "\n").chars().filter(|c| !c.is_control() || *c == '\n').take(5000).collect();
    let html = format!("<html><body dir=\"rtl\" style=\"text-align:right;font-family:Arial,sans-serif\">{}</body></html>", crate::report::esc(&text).replace('\n', "<br>"));
    let (outer, inner) = (format!("gn-{}", uuid::Uuid::new_v4().simple()), format!("gn-{}", uuid::Uuid::new_v4().simple()));
    let mut m = String::new();
    if !to.is_empty() {
        m += &format!("To: {}\r\n", to.join(",\r\n "));
    }
    m += &format!("Subject: {}\r\nX-Unsent: 1\r\nMIME-Version: 1.0\r\nContent-Type: multipart/mixed; boundary=\"{outer}\"\r\n\r\n", encoded_subject(subject));
    m += &format!("--{outer}\r\nContent-Type: multipart/alternative; boundary=\"{inner}\"\r\n\r\n");
    for (kind, body) in [("plain", text.replace('\n', "\r\n")), ("html", html)] {
        m += &format!("--{inner}\r\nContent-Type: text/{kind}; charset=UTF-8\r\nContent-Transfer-Encoding: base64\r\n\r\n{}", wrapped(body.as_bytes()));
    }
    m += &format!("--{inner}--\r\n--{outer}\r\nContent-Type: application/pdf; name=\"{name}\"\r\nContent-Transfer-Encoding: base64\r\nContent-Disposition: attachment; filename=\"{name}\"\r\n\r\n{}--{outer}--\r\n", wrapped(pdf));
    m.into_bytes()
}

/// A file as the Windows clipboard holds it (CF_HDROP): a `DROPFILES` head of 20 bytes, the full path in UTF-16, and
/// two zeros.
pub fn hdrop(path: &str) -> Vec<u8> {
    let mut v = Vec::with_capacity(24 + path.len() * 2);
    for n in [20u32, 0, 0, 0, 1] {
        v.extend_from_slice(&n.to_le_bytes()); // pFiles, pt.x, pt.y, fNC, fWide
    }
    for u in path.encode_utf16().chain([0, 0]) {
        v.extend_from_slice(&u.to_le_bytes());
    }
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::report::ReportRequest;

    #[test]
    fn phones_become_whatsapp_numbers_or_are_refused() {
        for (typed, want) in [
            ("050-1234567", "972501234567"),
            ("+972 50 123 4567", "972501234567"),
            ("972-(0)50-123-4567", "972501234567"),
            ("00972501234567", "972501234567"),
            ("03-1234567", "97231234567"),
            ("077 1234567", "972771234567"),
            ("+1 (212) 555-0100", "12125550100"),
        ] {
            assert_eq!(whatsapp_number(typed).unwrap(), want, "{typed}");
        }
        for bad in ["", "050-12345", "0501234567890", "1234567", "050-1234567 x", "050-1234567&text=x", "0601234567", "+0123456789"] {
            assert!(whatsapp_number(bad).is_err(), "{bad}");
        }
    }

    #[test]
    fn the_chat_address_holds_nothing_but_the_number_and_the_encoded_text() {
        let u = whatsapp_url(Some("972501234567"), "שלום & תודה?\nב").unwrap();
        assert!(u.starts_with("https://wa.me/972501234567?text=%D7%A9"));
        assert!(u.contains("%20%26%20") && u.contains("%3F%0A") && u.is_ascii() && u.matches('&').count() == 0);
        assert!(whatsapp_url(None, "x").unwrap().starts_with("https://wa.me/?text=x"));
        assert!(whatsapp_url(None, &"ש".repeat(400)).is_err());
    }

    #[test]
    fn a_contact_line_gives_a_phone_and_an_address() {
        let c = "דנה (מנהלת), 050-1234567, dana@example.com.";
        assert_eq!((find_phone(c).as_deref(), find_email(c).as_deref()), (Some("050-1234567"), Some("dana@example.com")));
        assert_eq!((find_phone("ח.פ. 512345678"), find_email("dana@")), (None, None));
    }

    #[test]
    fn a_wrong_address_is_not_repeated_in_the_error() {
        for (typed, says) in [("דנה.כהן@חברה", "example.com"), ("a@example.com, dana@@secret-site", "כתובת מספר 2")] {
            let e = recipients(typed).unwrap_err().to_string();
            assert!(e.contains(says) && !["דנה", "חברה", "dana", "secret"].iter().any(|x| e.contains(x)), "{e}");
        }
    }

    #[test]
    fn what_goes_out_is_a_copy_of_the_approved_bytes() {
        let dir = tempfile::tempdir().unwrap();
        let (a, b) = (private_copy(dir.path(), "GN-1-v1", b"%PDF-1").unwrap(), private_copy(dir.path(), "GN-1-v1", b"%PDF-2").unwrap());
        assert_eq!((std::fs::read(&a).unwrap(), std::fs::read(&b).unwrap()), (b"%PDF-1".to_vec(), b"%PDF-2".to_vec()));
        assert_eq!(a.file_name().unwrap(), "GN-1-v1.pdf");
    }

    #[test]
    fn drafts_and_copies_go_after_a_day_and_nothing_else_does() {
        let (reports, copies) = (tempfile::tempdir().unwrap(), tempfile::tempdir().unwrap());
        let file = |n: &str| { let p = reports.path().join(n); std::fs::write(&p, "x").unwrap(); p };
        let (eml, pdf, other) = (file("GN-2026-0001-v1.eml"), file("GN-2026-0001-v1.pdf"), file("mine.eml"));
        let copy = private_copy(copies.path(), "GN-1-v1", b"%PDF-1").unwrap();
        std::fs::create_dir(copies.path().join("mine")).unwrap();
        let after = |hours: u64| std::time::SystemTime::now() + std::time::Duration::from_secs(hours * 3600);
        clean_up(reports.path(), copies.path(), after(23));
        assert!(eml.exists() && copy.exists(), "he may still be sending it");
        clean_up(reports.path(), copies.path(), after(25));
        assert!(!eml.exists() && !copy.exists() && !copy.parent().unwrap().exists());
        assert!(pdf.exists() && other.exists() && copies.path().join("mine").exists());
        clean_up(&reports.path().join("none"), &copies.path().join("none"), after(25));
    }

    #[test]
    fn the_draft_is_unsent_right_to_left_and_nothing_can_add_a_header() {
        assert!(recipients("a@example.com\r\nBcc: b@example.com").is_err());
        let to = recipients("a@example.com; b@example.com").unwrap();
        let pdf = vec![7u8; 500];
        let m = String::from_utf8(eml_draft(&to, "סיכום עבודה\r\nBcc: x@example.com ארוך מאוד כדי שיהיו כמה שורות של נושא במכתב", "שלום <b>\nתודה", "GN-1-v1.pdf", &pdf)).unwrap();
        let (head, body) = m.split_once("\r\n\r\n").unwrap();
        assert!(head.starts_with("To: a@example.com,\r\n b@example.com\r\nSubject: =?UTF-8?B?"));
        assert!(head.contains("\r\nX-Unsent: 1\r\n") && !head.contains("Bcc"));
        assert!(m.lines().all(|l| l.len() <= 100), "short lines");
        let dec = |t: &str| base64::engine::general_purpose::STANDARD.decode(t.replace("\r\n", "")).unwrap();
        let subject: Vec<u8> = head.split("=?UTF-8?B?").skip(1).flat_map(|w| dec(w.split("?=").next().unwrap())).collect();
        assert_eq!(String::from_utf8(subject).unwrap(), "סיכום עבודה  Bcc: x@example.com ארוך מאוד כדי שיהיו כמה שורות של נושא במכתב");
        let part = |mark: &str| dec(body.split(mark).nth(1).unwrap().split_once("\r\n\r\n").unwrap().1.split("\r\n--").next().unwrap());
        assert_eq!(part("application/pdf"), pdf);
        let html = String::from_utf8(part("text/html")).unwrap();
        assert!(html.contains("dir=\"rtl\"") && html.contains("שלום &lt;b&gt;<br>תודה"));
        assert_eq!(String::from_utf8(part("text/plain")).unwrap(), "שלום <b>\r\nתודה");
    }

    #[test]
    fn the_clipboard_block_is_a_dropfiles_with_one_wide_path() {
        let b = hdrop("C:\\ד\\a.pdf");
        assert_eq!((b[0], b[16], b.len()), (20, 1, 20 + 2 * ("C:\\ד\\a.pdf".encode_utf16().count() + 2)));
        assert_eq!((&b[20..24], &b[b.len() - 4..]), (&b"C\0:\0"[..], &[0u8, 0, 0, 0][..]));
    }

    #[test]
    fn an_approval_holds_for_the_opened_file_only_and_a_new_export_ends_it() {
        let dir = tempfile::tempdir().unwrap();
        let s = Store::open_in_memory().unwrap();
        let c = s.add_client("C", "client", Some("050-1234567 a@example.com"), None).unwrap();
        s.add_project(c, "P", "adhoc").unwrap();
        s.issue_report(&ReportRequest { client_id: c, period_start: "2026-12-01".into(), period_end: "2026-12-31".into(), ..Default::default() }, "owner", None).unwrap();
        let rows = s.list_reports(Some(c)).unwrap();
        let (inner, cust) = (rows.iter().find(|r| r.kind == "full").unwrap(), rows.iter().find(|r| r.kind == "summary").unwrap());
        assert!(file_stem(inner).ends_with("-v1-internal") && file_stem(cust).ends_with("-v1"));
        let id = cust.id;
        assert_eq!(s.report_file_state(id, dir.path()).unwrap().file, None);
        let p = dir.path().join(format!("{}.pdf", file_stem(cust)));
        std::fs::write(&p, b"%PDF-1").unwrap();
        assert!(s.approve_report_file(id, dir.path(), "owner").is_err(), "not opened yet");
        s.report_opened(id, b"%PDF-1").unwrap();
        assert!(s.approved_file(id, dir.path()).is_err(), "not approved yet");
        assert!(s.approve_report_file(id, dir.path(), "owner").unwrap().approved);
        assert_eq!(s.approved_file(id, dir.path()).unwrap().1, b"%PDF-1");
        std::fs::write(&p, b"%PDF-2").unwrap();
        assert!(!s.report_file_state(id, dir.path()).unwrap().approved && s.approved_file(id, dir.path()).is_err(), "changed");
        std::fs::write(&p, b"%PDF-1").unwrap();
        s.report_exported(id).unwrap();
        assert!(s.approved_file(id, dir.path()).is_err(), "a new export, even with the same bytes");
        // a link out of the folder is not a report file
        #[cfg(unix)]
        {
            let out = tempfile::NamedTempFile::new().unwrap();
            std::fs::remove_file(&p).unwrap();
            std::os::unix::fs::symlink(out.path(), &p).unwrap();
            assert_eq!(report_file(dir.path(), cust), None);
        }
        // recipients come only with the customer's version, and the log holds no address
        let d = s.share_draft(id).unwrap();
        assert_eq!((d.customer, d.phone.as_deref(), d.email.as_deref()), (true, Some("050-1234567"), Some("a@example.com")));
        assert!(d.text.contains("01/12/2026 עד 31/12/2026"));
        let d = s.share_draft(inner.id).unwrap();
        assert_eq!((d.customer, d.phone, d.email), (false, None, None));
        s.report_shared(cust, "whatsapp", "owner").unwrap();
        let log = &s.audit_log(1).unwrap()[0];
        assert_eq!((log.action.as_str(), log.detail.as_deref()), ("report_share", Some("whatsapp")));
        assert!(log.target.ends_with("v1 customer"));
    }
}
