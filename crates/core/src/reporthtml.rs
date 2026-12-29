//! The two documents of a report as self-contained html (inline CSS, pictures and fonts as data URLs, no scripts),
//! printed to PDF by the desktop host. Everything that a person typed goes through `esc`.
//!
//! The customer's version is drawn from `CustomerDoc` alone. That structure has no field for a tool, a model, an account
//! or an internal cost, so none can slip into it by mistake.

use crate::biz::local_date;
use crate::convsum::Sum;
use crate::logoplace::{LogoPlacement, HEAD_H, NAME_W};
use crate::projectsum::{CostRow, ProjectCosts};
use crate::report::{BankSummary, CustomerOptions, ItemLine, Snapshot};
use base64::Engine;
use rust_decimal::Decimal;
use serde::Serialize;
use std::fmt::Write;

pub const INTERNAL_MARK: &str = "פנימי, לא לשליחה ללקוח";

// ---------------------------------------------------------------- small parts

pub fn esc(s: &str) -> String {
    let mut o = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => o.push_str("&amp;"),
            '<' => o.push_str("&lt;"),
            '>' => o.push_str("&gt;"),
            '"' => o.push_str("&quot;"),
            '\'' => o.push_str("&#39;"),
            '\t' => o.push(' '),
            c if c.is_control() && c != '\n' => {}
            c => o.push(c),
        }
    }
    o
}

/// A name or a title: its own direction, and it never moves the punctuation around it.
fn bdi(s: &str) -> String {
    format!("<bdi>{}</bdi>", esc(s))
}

/// Text of one or more lines, each in the direction of its own first letter.
fn text(s: &str) -> String {
    format!("<div class=\"text\">{}</div>", esc(s))
}

/// Numbers, dates and codes: always read from left to right.
fn num(s: &str) -> String {
    format!("<bdi dir=\"ltr\">{}</bdi>", esc(s))
}

fn hours(m: i64) -> String {
    let sign = if m < 0 { "-" } else { "" };
    let m = m.abs();
    num(&format!("{sign}{}:{:02}", m / 60, m % 60))
}

fn date(d: chrono::NaiveDate) -> String {
    num(&d.format("%d/%m/%Y").to_string())
}

fn day(s: Option<&str>, tz: chrono_tz::Tz) -> String {
    s.and_then(|d| if d.len() == 10 { d.parse().ok() } else { local_date(d, tz) }).map_or_else(|| "—".into(), date)
}

fn period(s: &Snapshot, tz: chrono_tz::Tz) -> String {
    format!("{} עד {}", day(Some(&s.request.period_start), tz), day(Some(&s.request.period_end), tz))
}

/// 1234567 → 1,234,567
fn grouped(digits: &str) -> String {
    let mut o = String::new();
    for (i, c) in digits.chars().enumerate() {
        if i > 0 && (digits.len() - i).is_multiple_of(3) {
            o.push(',');
        }
        o.push(c);
    }
    o
}

fn count(n: i64) -> String {
    num(&grouped(&n.max(0).to_string()))
}

/// `1,250.00 ₪`: the sign stands to the right of the number (GeekNet design rules, 12).
fn amount(v: Decimal, currency: &str) -> String {
    let sign = match currency {
        "ILS" => "₪",
        "USD" => "$",
        "EUR" => "€",
        c => c,
    };
    let r = crate::fx::round_money(v);
    if r.is_zero() && !v.is_zero() {
        return format!("פחות מ־{}", num(format!("0.01 {sign}").trim()));
    }
    let plain = format!("{:.2}", r.abs());
    let (whole, cents) = plain.split_once('.').unwrap_or((&plain, "00"));
    num(format!("{}{}.{cents} {sign}", if r.is_sign_negative() && !r.is_zero() { "-" } else { "" }, grouped(whole)).trim())
}

fn dec(v: Option<&str>) -> Option<Decimal> {
    v.and_then(|v| Decimal::from_str_exact(v).ok())
}

fn money(v: Option<&str>, currency: Option<&str>) -> String {
    dec(v).map_or_else(|| "—".into(), |v| amount(v, currency.unwrap_or("")))
}

fn status_he(s: &str) -> &'static str {
    match s {
        "new" => "חדש",
        "planning" => "בתכנון",
        "ready" => "מוכן לעבודה",
        "in_progress" => "בביצוע",
        "in_review" => "בבדיקה",
        "blocked" => "חסום",
        "waiting_client" => "ממתין ללקוח",
        "waiting_owner" => "ממתין לאישור בעל העסק",
        "done" => "בוצע",
        "delivered" => "נמסר ללקוח",
        "client_approved" => "אושר על ידי הלקוח",
        "paused" => "מושהה",
        "cancelled" => "בוטל",
        "reopened" => "נפתח מחדש",
        "closed" => "נסגר",
        _ => "לא ידוע",
    }
}

/// The state in the customer's words: what stops the work inside the business is not his concern.
fn customer_state(s: &str) -> &'static str {
    match s {
        "new" | "planning" | "ready" => "מתוכנן",
        "in_progress" | "in_review" | "blocked" | "waiting_owner" | "reopened" => "בביצוע",
        "waiting_client" => "ממתין ללקוח",
        "done" | "closed" => "בוצע",
        "delivered" => "נמסר",
        "client_approved" => "אושר",
        "paused" => "מושהה",
        "cancelled" => "בוטל",
        _ => "לא ידוע",
    }
}

fn kind_he(s: &str) -> &'static str {
    match s {
        "development" => "פיתוח",
        "change" => "שינוי",
        "addon" => "תוסף",
        "fix" => "תיקון",
        "maintenance" => "תחזוקה",
        _ => "אחר",
    }
}

fn decision_he(s: Option<&str>) -> &'static str {
    match s {
        Some("in_bank") => "כלול בבנק",
        Some("overage_billed") => "חריגה לחיוב",
        Some("overage_waived") => "חריגה ללא חיוב",
        Some("partial") => "חיוב חלקי",
        Some("not_billable") => "לא לחיוב",
        Some("pending") | None => "ממתין להחלטה",
        _ => "—",
    }
}

// ---------------------------------------------------------------- fonts

/// Nothing in a report is loaded from anywhere and nothing in it runs: pictures and fonts are inside the file.
const CSP: &str = "<meta http-equiv=\"Content-Security-Policy\" content=\"default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'\">";

const FONT_MARK: &str = "/*geeknet-fonts*/";
const HEEBO_HEBREW: &[u8] = include_bytes!("../../../apps/desktop/src/assets/fonts/heebo-hebrew.woff2");
const HEEBO_LATIN: &[u8] = include_bytes!("../../../apps/desktop/src/assets/fonts/heebo-latin.woff2");
const NOTO_ARABIC: &[u8] = include_bytes!("../../../apps/desktop/src/assets/fonts/noto-sans-arabic.woff2");

/// Puts the app's fonts into a report. They are added when a report is shown or printed and not kept in the database:
/// 57 KB for Heebo, and 221 KB more only for a report that has Arabic letters. An old report has no place for them.
pub fn with_fonts(html: &str) -> String {
    if !html.contains(FONT_MARK) {
        return html.to_string();
    }
    let face = |name: &str, font: &[u8], range: &str| {
        format!(
            "@font-face{{font-family:\"{name}\";font-weight:100 900;src:url(data:font/woff2;base64,{}) format(\"woff2\");unicode-range:{range}}}\n",
            base64::engine::general_purpose::STANDARD.encode(font)
        )
    };
    let mut css = face("Heebo", HEEBO_HEBREW, "U+0307-0308,U+0590-05FF,U+200C-2010,U+20AA,U+25CC,U+FB1D-FB4F");
    css += &face("Heebo", HEEBO_LATIN, "U+0000-00FF,U+0131,U+0152-0153,U+02BB-02BC,U+02C6,U+02DA,U+02DC,U+0304,U+0308,U+0329,U+2000-206F,U+20AC,U+2122,U+2191,U+2193,U+2212,U+2215,U+FEFF,U+FFFD");
    if html.chars().any(|c| matches!(c, '\u{0600}'..='\u{06FF}' | '\u{0750}'..='\u{077F}' | '\u{08A0}'..='\u{08FF}' | '\u{FB50}'..='\u{FDFF}' | '\u{FE70}'..='\u{FEFC}')) {
        css += &face("Noto Sans Arabic", NOTO_ARABIC, "U+0600-06FF,U+0750-077F,U+08A0-08FF,U+FB50-FDFF,U+FE70-FEFC");
    }
    // the first one is the mark in the style element: nothing that a person typed stands before it
    html.replacen(FONT_MARK, &css, 1)
}

// ---------------------------------------------------------------- frame of a page

/// Colours and sizes of an official document (GeekNet design rules, 19). The business's own colour is the line under
/// the head and beside the total, never the colour of text, so every choice stays readable.
const CSS: &str = r#"* { box-sizing: border-box; }
html { direction: rtl; }
body { margin: 0; font-family: Heebo, "Noto Sans Arabic", "Segoe UI", Arial, sans-serif; font-size: 10.5pt; line-height: 1.45; color: #1f2430; text-align: right; -webkit-print-color-adjust: exact; print-color-adjust: exact; }
.strip { position: relative; margin: 0 auto; }
.logo { position: absolute; overflow: hidden; }
.logo img { position: absolute; max-width: none; }
.name { position: absolute; top: 0; bottom: 0; left: 50%; transform: translateX(-50%); display: flex; flex-direction: column; justify-content: center; text-align: center; overflow: hidden; font-size: 12pt; font-weight: 700; line-height: 1.25; color: #2a2356; }
.name span { display: -webkit-box; -webkit-box-orient: vertical; -webkit-line-clamp: 3; overflow: hidden; overflow-wrap: anywhere; }
.line { border-top: 0.6mm solid; margin: 3mm 0 4mm; }
h1 { font-size: 21pt; line-height: 1.2; margin: 0 0 1mm; color: #2a2356; }
h2 { font-size: 14pt; line-height: 1.3; margin: 6mm 0 2mm; color: #2a2356; break-after: avoid; }
bdi { unicode-bidi: isolate; }
bdi[dir=ltr] { white-space: nowrap; }
.text { white-space: pre-line; unicode-bidi: plaintext; text-align: right; overflow-wrap: anywhere; }
.muted { color: #5b6070; font-size: 9.5pt; }
.meta { display: grid; grid-template-columns: max-content 1fr max-content 1fr; gap: 1mm 4mm; margin: 0 0 4mm; }
.meta dt { color: #5b6070; }
.meta dd { margin: 0; font-weight: 500; overflow-wrap: anywhere; }
table { width: 100%; border-collapse: collapse; margin: 1mm 0 3mm; font-size: 10pt; font-variant-numeric: tabular-nums; }
thead { display: table-header-group; }
tfoot { display: table-row-group; font-weight: 700; }
tr { break-inside: avoid; }
th, td { border: 0.25mm solid #cdd0da; padding: 1.4mm 2mm; text-align: right; vertical-align: top; }
th { background: #e8e9f1; font-weight: 600; }
.note { background: #f5f6fa; border: 0.25mm solid #cdd0da; padding: 2mm 3mm; margin: 2mm 0; }
.small { margin-top: 6mm; padding-top: 2mm; border-top: 0.25mm solid #cdd0da; color: #5b6070; font-size: 9pt; }
.keep { break-inside: avoid; }
.figures { display: flex; gap: 4mm; margin: 0 0 3mm; }
.figures > div { flex: 1; border: 0.25mm solid #cdd0da; padding: 2mm 3mm; }
.figures b { display: block; font-size: 14pt; color: #2a2356; }
.mark { text-align: center; font-weight: 700; border: 0.5mm solid #a3182f; color: #a3182f; background: #fff; padding: 1.5mm; margin: 0 0 3mm; }
.total { display: flex; justify-content: space-between; align-items: baseline; gap: 6mm; border: 0.25mm solid #cdd0da; border-right: 1.5mm solid; padding: 3mm 4mm; margin: 4mm 0; break-inside: avoid; }
.total b { font-size: 18pt; color: #2a2356; }
ul { margin: 1mm 0; padding: 0 6mm 0 0; }
"#;

struct Page<'a> {
    title: &'a str,
    number: &'a str,
    version: i64,
    color: &'a str,
    internal: bool,
}

fn open(p: &Page) -> String {
    // A page box has no markup, so a number inside Hebrew is kept in place with isolate characters.
    let number: String = p.number.chars().filter(|c| c.is_alphanumeric() || *c == '-').collect();
    let foot = "font: 9pt Heebo, 'Segoe UI', Arial, sans-serif; color: #5b6070; direction: rtl;";
    let mark = if p.internal { format!("@top-center {{ content: \"{INTERNAL_MARK}\"; font: 700 10pt Heebo, 'Segoe UI', Arial, sans-serif; color: #a3182f; direction: rtl; }}") } else { String::new() };
    format!(
        "<!DOCTYPE html><html lang=\"he\" dir=\"rtl\"><head><meta charset=\"utf-8\">{CSP}<title>{title} {num}</title><style>{FONT_MARK}\n\
         @page {{ size: {size}; margin: 16mm {side}mm 18mm;\n  @bottom-right {{ content: \"{title}\\a0 \\b7 \\a0 \\2066 {number}\\2069 {ver}\"; {foot} }}\n  \
         @bottom-left {{ content: \"עמוד \" counter(page) \" מתוך \" counter(pages); {foot} }}\n  {mark} }}\n\
         {CSS}.line, .total {{ border-color: {color}; }}\n.total {{ border-top-color: #cdd0da; border-bottom-color: #cdd0da; border-left-color: #cdd0da; }}\n\
         .strip {{ height: {HEAD_H}mm; }}\n.name {{ width: {NAME_W}mm; }}\n/* on screen: a sheet at its printed width, so that the head looks as it will be printed */\n@media screen {{ html {{ background: #e8e9f1; }} body {{ {sheet} margin: 0 auto; padding: 8mm; background: #fff; }} .mark {{ position: sticky; top: 0; z-index: 1; }} }}\n</style></head><body>",
        title = esc(p.title),
        num = esc(p.number),
        size = if p.internal { "A4 landscape" } else { "A4" },
        side = if p.internal { 14 } else { 16 },
        sheet = if p.internal { "min-width: 194mm; max-width: 285mm;" } else { "width: 194mm;" },
        // a draft has no version yet
        ver = if p.version > 0 { format!("\\a0 \\b7 \\a0 גרסה {}", p.version) } else { String::new() },
        color = if crate::brand::valid_color(p.color) { p.color } else { "#2a2356" },
    )
}

struct Logo<'a> {
    src: &'a str,
    alt: &'a str,
    place: Option<LogoPlacement>,
}

/// The strip of the head: the business logo on the right, its name in the middle, the customer's logo on the left.
fn strip(name: &str, business: Logo, client: Option<Logo>) -> String {
    let mut h = String::from("<div class=\"strip\">");
    for (logo, side) in [(Some(business), "right"), (client, "left")] {
        let Some(l) = logo else { continue };
        if let Ok((_, w, ht)) = crate::brand::validate_logo_data_url(l.src) {
            let img = (w, ht);
            h += &l.place.map_or_else(|| LogoPlacement::auto(img), |p| p.fit(img)).html(l.src, l.alt, img, side);
        }
    }
    let _ = write!(h, "<div class=\"name\"><span>{}</span></div></div><div class=\"line\"></div>", bdi(name));
    h
}

fn meta(rows: &[(&str, String)]) -> String {
    let mut h = String::from("<dl class=\"meta\">");
    for (k, v) in rows {
        let _ = write!(h, "<dt>{k}</dt><dd>{v}</dd>");
    }
    h + "</dl>"
}

fn names(v: &[String]) -> String {
    v.iter().map(|n| bdi(n)).collect::<Vec<_>>().join(", ")
}

/// `kind` "full" = the internal report, anything else = the customer's version. Fonts: `with_fonts`.
pub fn render_html(s: &Snapshot, kind: &str) -> String {
    if kind == "full" {
        internal_html(s)
    } else {
        customer_html(&CustomerDoc::from(s))
    }
}

// ---------------------------------------------------------------- the customer's version

#[derive(Debug, Clone, Serialize)]
struct CustomerRow {
    title: String,
    /// Project of a line without a task, when there are several.
    project: Option<String>,
    state: &'static str,
    done_on: Option<String>,
    outcome: Option<String>,
    minutes: i64,
    amount: Option<(Decimal, String)>,
}

/// Everything that the customer's version can say. Nothing else reaches it.
#[derive(Debug, Clone, Serialize)]
pub struct CustomerDoc {
    number: String,
    version: i64,
    date: String,
    color: String,
    business_name: String,
    business_lines: Vec<String>,
    business_logo: String,
    client_logo: Option<String>,
    places: crate::logoplace::LogoPair,
    client: String,
    projects: Vec<String>,
    period: String,
    options: CustomerOptions,
    rows: Vec<CustomerRow>,
    minutes: i64,
    total: Option<(Decimal, String)>,
    /// (name, hours left)
    banks: Vec<(String, i64)>,
    terms: Option<String>,
    footer: Option<String>,
}

/// Why the customer's version has no computed total.
fn total_missing(s: &Snapshot) -> Vec<&'static str> {
    let t = &s.totals;
    let mut why = vec![];
    if t.mixed_currency {
        why.push("mixed_currency");
    }
    if t.overage_undecided_minutes > 0 {
        why.push("undecided");
    }
    if t.unpriced_minutes > 0 || t.uncovered_minutes > 0 || (t.final_amount.is_none() && !t.mixed_currency) {
        why.push("no_rate");
    }
    why
}

impl From<&Snapshot> for CustomerDoc {
    fn from(s: &Snapshot) -> Self {
        let tz: chrono_tz::Tz = s.tz.parse().unwrap_or(chrono_tz::Asia::Jerusalem);
        let o = s.request.customer.clone();
        let (b, t) = (&s.branding, &s.totals);
        // a part of the hours without a price: the sum would be too small, so there is none
        let computed = || if total_missing(s).is_empty() { Some((dec(t.final_amount.as_deref())?, t.currency.clone().unwrap_or_default())) } else { None };
        let typed = s.request.manual_total.as_ref().and_then(|m| Some((dec(Some(&m.amount))?, m.currency.clone())));
        let by_hand = typed.is_some();
        let rows = s
            .items
            .iter()
            .filter(|i| i.status != "cancelled" || i.worked_minutes > 0)
            .map(|i| CustomerRow {
                title: if i.no_task { "עבודה כללית בפרויקט".into() } else { i.title.clone() },
                project: i.project.clone(),
                state: match customer_state(&i.status) {
                    _ if i.no_task => "—",
                    // work was already done on it
                    "מתוכנן" if i.worked_minutes > 0 => "בביצוע",
                    x => x,
                },
                done_on: i.delivered_at.as_deref().or(i.completed_at.as_deref()).map(|d| day(Some(d), tz)),
                outcome: i.outcome.clone().filter(|x| o.outcome && !x.trim().is_empty()),
                minutes: i.worked_minutes,
                // amounts of the lines would argue with a total typed by hand
                amount: dec(i.amount.as_deref()).filter(|a| o.amounts && !by_hand && !a.is_zero()).map(|a| (a, i.currency.clone().or_else(|| t.currency.clone()).unwrap_or_default())),
            })
            .collect();
        let banks: Vec<&BankSummary> = if s.banks.is_empty() { s.bank.iter().collect() } else { s.banks.iter().collect() };
        CustomerDoc {
            number: s.number.clone(),
            version: s.version,
            date: day(Some(&s.generated_at), tz),
            color: b.color.clone(),
            business_name: b.business_name.clone(),
            business_lines: [&b.header, &b.contact, &b.address, &b.business_id].into_iter().flatten().cloned().collect(),
            business_logo: s.logo_data_url.clone(),
            client_logo: s.client_logo.clone(),
            places: s.logo_places,
            client: s.client_name.clone(),
            projects: s.project_names.clone(),
            period: period(s, tz),
            rows,
            minutes: t.worked_minutes,
            total: if o.amounts { typed.or_else(computed) } else { None },
            banks: if o.bank_balance { banks.iter().map(|b| (b.name.clone(), b.closing_minutes)).collect() } else { vec![] },
            terms: b.terms.clone().filter(|_| o.terms),
            footer: b.footer.clone().filter(|_| o.terms),
            options: o,
        }
    }
}

/// What to look at before the customer's version goes out. For the screen only.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct CustomerCheck {
    /// The total in the document. None = there is none, and `total_missing` says why.
    pub total: Option<String>,
    pub currency: Option<String>,
    pub by_hand: bool,
    /// undecided | no_rate | mixed_currency
    pub total_missing: Vec<&'static str>,
    pub undecided_minutes: i64,
    /// Texts that he typed and that name an AI tool: they do reach the customer.
    pub ai_words: Vec<String>,
}

/// Does a text name an AI tool? A maker's own word counts also with a version or another word stuck to it (GPT4,
/// ClaudeCode, claude_code). A name that is an ordinary word too counts only alone or with a number. A Hebrew or Arabic
/// letter beside a Latin name is no part of it (בClaude).
fn names_ai(text: &str) -> bool {
    static RE: std::sync::OnceLock<regex::Regex> = std::sync::OnceLock::new();
    const PATTERN: &str = r"(?ix)
        # nothing else has these letters
          gpt | openai | deep[\ _-]?seek | midjourney | notebooklm | elevenlabs | openrouter | hugging[\ _-]?face
        | stable[\ _-]?diffusion | dall[-·]e | dalle[\ _-]?[23] | ollama | mixtral | qwen | a\.i\.
        # names, not in the middle of a word (philanthropic, Claudette, grokking)
        | (?:^|[^\p{Latin}]) (?:claude|anthropic|gemini|copilot|codex|grok|perplexity|antigravity|llama[\ -]?[0-9])
          (?:$|[^\p{Latin}]|ai|api|app|bot|cli|code|desktop|max|pro|web)
        | (?-i: (?:^|[^\p{Latin}]) (?:[Cc]laude|[Aa]nthropic|[Gg]emini|[Cc]opilot|[Cc]odex|[Gg]rok|[Pp]erplexity|[Aa]ntigravity) [A-Z] )
        | (?-i: [a-z] (?:Claude|Anthropic|Gemini|Copilot|Codex|Grok|Perplexity|Antigravity) (?:$|[^a-z]) )
        # ordinary words too
        | (?:^|[^\p{Latin}]) (?:cursor|sonnet|opus|haiku|fable) (?:$|[^\p{Latin}])
        | (?:^|[^\p{Latin}\p{N}]) (?:ai|genai|xai|llms?|o[134]-(?:mini|pro|preview)) (?:$|[^\p{Latin}\p{N}])
        # Hebrew, with the small words that are written together with the next one
        | בינה\ ה?מלאכותית | בינה\ יוצרת | מודלי?\ ה?שפה
        | (?:^|[^א-ת]) [ובכלמשה]{0,3} (?: קלוד | קלאוד | ג['׳’`]?י?מיני | (?:צ['׳’`]?אט[\ -]?)?ג['׳’`]?י[\ -]?פי[\ -]?טי | קו[\ -]?פיילוט | מיד[\ -]?ג['׳’`]?ורני
          | פרפלקסיטי | דיפ[\ -]?סיק | גרוק | אנתרופיק ) (?:$|[^א-ת])
        | ذكاء\ (?:ال)?[اإ]صطناعي | كلود\ كود | جي\ بي\ تي | جيميني | كوبايلوت";
    RE.get_or_init(|| regex::Regex::new(PATTERN).expect("fixed pattern")).is_match(text)
}

pub fn customer_check(s: &Snapshot) -> CustomerCheck {
    let doc = CustomerDoc::from(s);
    let typed = doc.rows.iter().flat_map(|r| [Some(&r.title), r.outcome.as_ref(), r.project.as_ref()]).flatten();
    let typed = typed.chain(&doc.projects).chain(&doc.business_lines).chain(&doc.terms).chain(&doc.footer).chain(doc.banks.iter().map(|b| &b.0));
    let mut ai_words: Vec<String> = typed.filter(|t| names_ai(t)).map(|t| t.chars().take(120).collect()).collect();
    ai_words.dedup();
    ai_words.truncate(20);
    CustomerCheck {
        total: doc.total.as_ref().map(|t| t.0.to_string()),
        currency: doc.total.as_ref().map(|t| t.1.clone()).filter(|c| !c.is_empty()),
        by_hand: s.request.manual_total.is_some() && doc.options.amounts,
        total_missing: total_missing(s),
        undecided_minutes: s.totals.overage_undecided_minutes,
        ai_words,
    }
}

fn customer_html(d: &CustomerDoc) -> String {
    let o = &d.options;
    let title = "סיכום עבודה";
    let mut h = open(&Page { title, number: &d.number, version: d.version, color: &d.color, internal: false });
    let client = d.client_logo.as_deref().map(|src| Logo { src, alt: &d.client, place: d.places.client });
    h += &strip(&d.business_name, Logo { src: &d.business_logo, alt: &d.business_name, place: d.places.business }, client);
    let _ = write!(h, "<h1>{title}</h1>");
    if !d.business_lines.is_empty() {
        let _ = write!(h, "<p class=\"muted\" style=\"margin:0 0 3mm\">{}</p>", d.business_lines.iter().map(|l| bdi(l)).collect::<Vec<_>>().join(" · "));
    }
    h += &meta(&[
        ("לקוח", bdi(&d.client)),
        ("תקופה", d.period.clone()),
        (if d.projects.len() > 1 { "פרויקטים" } else { "פרויקט" }, names(&d.projects)),
        ("תאריך", d.date.clone()),
    ]);
    let amounts = d.rows.iter().any(|r| r.amount.is_some());
    h += "<table><thead><tr><th>משימה</th><th style=\"width:26mm\">מצב</th>";
    for (on, name, w) in [(o.dates, "הושלמה בתאריך", 30), (o.hours_per_task, "שעות", 20), (amounts, "סכום", 30)] {
        if on {
            let _ = write!(h, "<th style=\"width:{w}mm\">{name}</th>");
        }
    }
    h += "</tr></thead><tbody>";
    for r in &d.rows {
        let _ = write!(h, "<tr><td>{}{}", bdi(&r.title), r.project.as_deref().map(|p| format!(" · {}", bdi(p))).unwrap_or_default());
        if let Some(x) = &r.outcome {
            let _ = write!(h, "<div class=\"muted\">{}</div>", text(x));
        }
        let _ = write!(h, "</td><td>{}</td>", r.state);
        if o.dates {
            let _ = write!(h, "<td>{}</td>", r.done_on.as_deref().unwrap_or("—"));
        }
        if o.hours_per_task {
            let _ = write!(h, "<td>{}</td>", hours(r.minutes));
        }
        if amounts {
            let _ = write!(h, "<td>{}</td>", r.amount.as_ref().map_or_else(|| "—".into(), |a| amount(a.0, &a.1)));
        }
        h += "</tr>";
    }
    if d.rows.is_empty() {
        let _ = write!(h, "<tr><td colspan=\"{}\">אין משימות בתקופה.</td></tr>", 2 + i32::from(o.dates) + i32::from(o.hours_per_task) + i32::from(amounts));
    }
    h += "</tbody></table>";
    let _ = write!(h, "<div class=\"total\"><span>סך שעות העבודה</span><b>{}</b></div>", hours(d.minutes));
    if let Some((v, c)) = &d.total {
        let _ = write!(h, "<div class=\"total\"><span>סך הכול לתשלום</span><b>{}</b></div>", amount(*v, c));
    }
    for (name, left) in &d.banks {
        let which = if d.banks.len() > 1 { format!(" ({})", bdi(name)) } else { String::new() };
        let _ = write!(h, "<p>יתרה בבנק השעות{which}: {} שעות</p>", hours(*left));
    }
    if let Some(t) = &d.terms {
        let _ = write!(h, "<div class=\"keep\"><h2>הערות ותנאים</h2>{}</div>", text(t));
    }
    let _ = write!(h, "<div class=\"small\">מסמך זה אינו חשבונית מס ואינו קבלה.{}</div></body></html>", d.footer.as_deref().map(|f| format!(" {}", bdi(f))).unwrap_or_default());
    h
}

// ---------------------------------------------------------------- the internal report

const UNKNOWN: &str = "לא ידוע";

/// One sort of money of a line: dollars, and under them shekels. None and some request without a price = not known,
/// None and every request priced = there is no such work.
fn both(usd: Option<Decimal>, ils: Option<Decimal>, unpriced: bool) -> String {
    match usd {
        None if unpriced => UNKNOWN.into(),
        None => "אין".into(),
        Some(u) => format!("<div>{}</div><div>{}</div>", amount(u, "USD"), ils.map_or_else(|| format!("בשקלים: {UNKNOWN}"), |i| amount(i, "ILS"))),
    }
}

/// Real API money and the estimate together: the worth by API prices. A part without a rate makes the shekels unknown.
fn worth(r: &CostRow) -> (Option<Decimal>, Option<Decimal>) {
    let s: &Sum = &r.sum;
    let parts = [(dec(s.api_usd.as_deref()), dec(r.api_ils.as_deref())), (dec(s.estimate_usd.as_deref()), dec(r.estimate_ils.as_deref()))];
    let known: Vec<_> = parts.iter().filter(|p| p.0.is_some()).collect();
    if known.is_empty() {
        return (None, None);
    }
    (known.iter().map(|p| p.0).sum(), known.iter().map(|p| p.1).sum())
}

fn tool_name(r: &CostRow) -> String {
    let maker = r.provider.as_deref().map(|p| match p {
        "anthropic" => "Anthropic",
        "openai" => "OpenAI",
        "google" => "Google",
        "xai" => "xAI",
        p => p,
    });
    // an account never belongs here, whatever a source wrote in the name of its tool
    match (r.label.as_deref().filter(|l| !l.contains('@')), maker) {
        (Some(l), Some(m)) => format!("<div>{}</div><div class=\"muted\">{}</div>", bdi(l), bdi(m)),
        (Some(l), None) => bdi(l),
        (None, Some(m)) => format!("<div>כלי לא ידוע</div><div class=\"muted\">{}</div>", bdi(m)),
        (None, None) => "כלי לא ידוע".into(),
    }
}

fn ai_row(name: &str, r: &CostRow, cell: &str) -> String {
    let s = &r.sum;
    let unpriced = s.requests_without_cost > 0;
    let tokens = match s.tokens {
        None => UNKNOWN.into(),
        Some(t) if s.requests_without_tokens > 0 => format!("{}<div class=\"muted\">בלי {} בקשות שלא ידוע</div>", count(t), count(s.requests_without_tokens)),
        Some(t) => count(t),
    };
    let (usd, ils) = worth(r);
    [
        name.to_string(),
        count(s.requests),
        tokens,
        both(dec(s.api_usd.as_deref()), dec(r.api_ils.as_deref()), unpriced),
        both(dec(s.estimate_usd.as_deref()), dec(r.estimate_ils.as_deref()), unpriced),
        both(usd, ils, true),
        count(s.requests_without_cost),
    ]
    .iter()
    .fold(String::from("<tr>"), |h, c| h + &format!("<{cell}>{c}</{cell}>"))
        + "</tr>"
}

fn ai_html(ai: Option<&ProjectCosts>) -> String {
    let mut h = String::from("<h2>עבודת AI לפי כלי</h2>");
    let Some(ai) = ai else { return h + "<p>לא ידוע: עבודת ה־AI לא נספרה, כי הדוח כולל יותר מ־100 פרויקטים.</p>" };
    let Some(total) = &ai.total else { return h + "<p>לא נמצאה עבודת AI בפרויקט בתקופה הזאת.</p>" };
    h += "<table><thead><tr><th>כלי</th><th>בקשות</th><th>טוקנים</th><th>חיוב API בפועל</th><th>אומדן למנוי חודשי</th><th>שווי לפי מחירי API</th><th>בקשות בלי מחיר</th></tr></thead><tbody>";
    for r in &ai.by_tool {
        h += &ai_row(&tool_name(r), r, "td");
    }
    h += "</tbody><tfoot>";
    h += &ai_row("סך הכול על סוכני AI", total, "td");
    h += "</tfoot></table><div class=\"muted\">במנוי חודשי הסכום הוא אומדן לפי מחירי API, ולא חיוב. כל יום הומר לשקלים לפי השער של אותו יום.</div>";
    if total.sum.requests_without_cost > 0 {
        let _ = write!(h, "<div class=\"muted\">הסכומים לא כוללים {} בקשות שהמחיר שלהן לא ידוע.</div>", count(total.sum.requests_without_cost));
    }
    h
}

/// Hours of a work item in the internal report.
fn hours_cell(i: &ItemLine) -> String {
    let mut h = format!("<div>בוצע: {}</div><div>נוכה: {}</div><div>חריגה: {}</div>", hours(i.worked_minutes), hours(i.deducted_minutes), hours(i.overage_minutes));
    for (k, m) in [("לחיוב", i.billed_minutes), ("ללא חיוב", i.waived_minutes), ("ממתין להחלטה", i.undecided_minutes), ("בלי חיוב", i.non_billable_minutes), ("לא מכוסה בבנק", i.uncovered_minutes), ("טרם אושר", i.pending_minutes)] {
        if m > 0 {
            let _ = write!(h, "<div>{k}: {}</div>", hours(m));
        }
    }
    h
}

fn billing_cell(i: &ItemLine, cur: Option<&str>) -> String {
    if i.overage_minutes == 0 && i.decision.is_none() {
        return match i.worked_minutes {
            0 => "—",
            w if w == i.non_billable_minutes => "עבודה בלי חיוב",
            w if w == i.uncovered_minutes => "לא מכוסה בבנק שעות",
            _ => "במסגרת הבנק, ללא חריגה",
        }
        .into();
    }
    let cur = i.currency.as_deref().or(cur);
    let mut c = format!("<div>{}</div><div>סכום: {}</div>", decision_he(i.decision.as_deref()), money(i.amount.as_deref(), cur));
    if let Some(w) = i.waived_amount.as_deref().filter(|w| dec(Some(w)).is_some_and(|d| !d.is_zero())) {
        let _ = write!(c, "<div>נמחל: {}</div>", money(Some(w), cur));
    }
    if i.undecided_minutes > 0 {
        let _ = write!(c, "<div>ממתין להחלטה: {}</div>", hours(i.undecided_minutes));
    }
    if let Some(r) = &i.decision_reason {
        let _ = write!(c, "<div class=\"muted\">סיבה: {} ({})</div>", bdi(r), bdi(i.decision_by.as_deref().unwrap_or("")));
    }
    c
}

fn items_html(s: &Snapshot, tz: chrono_tz::Tz, cur: Option<&str>) -> String {
    let mut h = String::from("<h2>פירוט דרישות ומשימות</h2><table style=\"font-size:9.5pt\"><thead><tr><th style=\"width:7%\">מזהה</th><th style=\"width:27%\">מה הלקוח ביקש ומה בוצע</th><th style=\"width:9%\">סוג ומצב</th><th style=\"width:16%\">תאריכים</th><th style=\"width:8%\">אחראי</th><th style=\"width:12%\">שעות</th><th style=\"width:12%\">חיוב</th><th>הערה</th></tr></thead><tbody>");
    for i in &s.items {
        if i.no_task {
            let _ = write!(
                h,
                "<tr><td>—</td><td colspan=\"4\"><b>{}{}</b><div class=\"muted\">שעות שנרשמו בפרויקט בלי לשייך אותן למשימה.</div></td><td>{}</td><td>{}</td><td>—</td></tr>",
                esc(&i.title),
                i.project.as_deref().map(|p| format!(" · {}", bdi(p))).unwrap_or_default(),
                hours_cell(i),
                billing_cell(i, cur),
            );
            continue;
        }
        let mut what = format!("<b>{}</b>", bdi(&i.title));
        if let Some(r) = i.request.as_deref().filter(|r| *r != i.title) {
            what += &text(r);
        }
        let _ = write!(what, "<div class=\"muted\">בוצע: {}</div>", i.outcome.as_deref().map_or_else(|| "—".into(), text));
        if !i.ai_models.is_empty() {
            let _ = write!(what, "<div class=\"muted\">מודלים: {}</div>", names(&i.ai_models));
        }
        if let Some(c) = &i.ai_cost_usd {
            let _ = write!(what, "<div class=\"muted\">שווי AI לפי מחירי API: {}</div>", money(Some(c), Some("USD")));
        }
        let dates: String = [("בקשה", &i.received_at), ("התחלה", &i.actual_start), ("השלמה", &i.completed_at), ("מסירה", &i.delivered_at), ("אישור לקוח", &i.client_approved_at)]
            .iter()
            .map(|(k, v)| format!("<div>{k}: {}</div>", day(v.as_deref(), tz)))
            .collect();
        let note: String = [("חסם", &i.blockers), ("הבא", &i.next_action), ("תוצר", &i.artifact_ref)].iter().filter_map(|(k, v)| Some(format!("<div>{k}: {}</div>", bdi(v.as_deref()?)))).collect();
        let _ = write!(
            h,
            "<tr><td>{}</td><td>{what}</td><td>{}<br><b>{}</b></td><td>{dates}</td><td>{}</td><td>{}</td><td>{}</td><td>{}</td></tr>",
            num(&i.code),
            kind_he(&i.kind),
            status_he(&i.status),
            i.owner.as_deref().map_or_else(|| "—".into(), bdi),
            hours_cell(i),
            billing_cell(i, cur),
            if note.is_empty() { "—" } else { &note },
        );
    }
    if s.items.is_empty() {
        h += "<tr><td colspan=\"8\">אין דרישות או משימות בתקופה.</td></tr>";
    }
    h + "</tbody></table>"
}

fn internal_html(s: &Snapshot) -> String {
    let tz: chrono_tz::Tz = s.tz.parse().unwrap_or(chrono_tz::Asia::Jerusalem);
    let (b, t) = (&s.branding, &s.totals);
    let cur = t.currency.as_deref();
    let title = "דוח פנימי";
    let mut h = open(&Page { title, number: &s.number, version: s.version, color: &b.color, internal: true });
    let _ = write!(h, "<div class=\"mark\">{INTERNAL_MARK}</div>");
    let client = s.client_logo.as_deref().map(|src| Logo { src, alt: &s.client_name, place: s.logo_places.client });
    h += &strip(&b.business_name, Logo { src: &s.logo_data_url, alt: &b.business_name, place: s.logo_places.business }, client);
    let _ = write!(h, "<h1>{title}: עבודה, חיוב ועלויות AI</h1>");
    h += &meta(&[
        ("לקוח", bdi(&s.client_name)),
        ("מספר דוח", if s.version > 0 { format!("{} גרסה {}", bdi(&s.number), num(&s.version.to_string())) } else { bdi(&s.number) }),
        ("פרויקט", names(&s.project_names)),
        ("תאריך הפקה", day(Some(&s.generated_at), tz)),
        ("תקופה", period(s, tz)),
        ("אזור זמן", num(&s.tz)),
    ]);
    let ai_total = match &s.ai {
        None => UNKNOWN.into(),
        Some(a) => a.total.as_ref().map_or_else(|| "אין".into(), |r| {
            let (usd, ils) = worth(r);
            both(usd, ils, true)
        }),
    };
    // the sum alone would look final while some of the hours have no decision
    let waiting = if t.overage_undecided_minutes > 0 { format!("<span class=\"muted\">לא כולל {} שעות שממתינות להחלטת חיוב</span>", hours(t.overage_undecided_minutes)) } else { String::new() };
    let _ = write!(
        h,
        "<div class=\"figures keep\"><div>שעות שאושרו<b>{}</b></div><div>סכום לחיוב<b>{}</b>{waiting}</div><div>סך הכול על סוכני AI, שווי לפי מחירי API<b>{ai_total}</b></div></div>",
        hours(t.worked_minutes),
        t.final_amount.as_deref().map_or_else(|| UNKNOWN.into(), |a| money(Some(a), cur)),
    );
    if let Some(p) = &s.progress {
        let n = |k: &str| count(p[k].as_i64().unwrap_or(0));
        let pct = p["percent"].as_str().map_or_else(|| "לא ניתן לחשב".into(), |v| num(&format!("{v}%")));
        let _ = write!(
            h,
            "<h2>מצב הפרויקט</h2><div>{} משימות · {} הושלמו · {} נמסרו · {} אושרו על ידי הלקוח · {} חסומות · התקדמות: {pct} <span class=\"muted\">(חלק משוקלל של המשימות שהושלמו)</span></div>",
            n("items"), n("completed"), n("delivered"), n("client_approved"), n("blocked"),
        );
    }
    h += &ai_html(s.ai.as_ref());
    if s.request.ai_exposure != "none" {
        let sec = |v: Option<i64>| v.map_or_else(|| UNKNOWN.into(), |v| hours(v / 60));
        let _ = write!(
            h,
            "<div>זמן AI מצטבר: {} · זמן AI בלי חפיפות: {}</div><div class=\"muted\">זמן AI אינו שעות עבודה לחיוב ואינו מנוכה מבנק השעות.</div>",
            sec(t.ai_cumulative_secs),
            sec(t.ai_wall_secs)
        );
    }
    h += "<h2>סיכום שעות</h2><table><thead><tr><th>סעיף</th><th style=\"width:40mm\">שעות</th></tr></thead><tbody>";
    for (k, v) in [
        ("שעות עבודה שאושרו בתקופה", t.worked_minutes),
        ("מתוכן נוכו מבנק השעות", t.deducted_minutes),
        ("מתוכן מעבר לבנק (חריגה)", t.overage_minutes),
        ("חריגה שאושרה לחיוב", t.overage_billed_minutes),
        ("חריגה ללא חיוב (ויתור)", t.overage_waived_minutes),
        ("חריגה שממתינה להחלטה", t.overage_undecided_minutes),
        ("מתוכן עבודה בלי חיוב", t.non_billable_minutes),
        ("מתוכן לא מכוסות בבנק שעות", t.uncovered_minutes),
        ("שעות שטרם אושרו", t.pending_minutes),
    ] {
        let _ = write!(h, "<tr><td>{k}</td><td>{}</td></tr>", hours(v));
    }
    h += "</tbody></table>";
    if t.overage_waived_minutes > 0 {
        let _ = write!(h, "<div class=\"note\">בוצעו {} שעות מעבר לבנק; בעל העסק אישר שלא לחייב בגין {} מהן.</div>", hours(t.overage_minutes), hours(t.overage_waived_minutes));
    }
    // reports stored before `banks` existed hold only `bank`
    let banks: Vec<&BankSummary> = if s.banks.is_empty() { s.bank.iter().collect() } else { s.banks.iter().collect() };
    for bk in &banks {
        let _ = write!(h, "<div class=\"keep\"><h2>בנק שעות: {}</h2><table><thead><tr><th>יתרת פתיחה</th><th>תוספות</th><th>ניצול</th><th>התאמות</th><th>יתרת סגירה</th></tr></thead><tbody><tr>", bdi(&bk.name));
        for v in [bk.opening_minutes, bk.added_minutes, bk.used_minutes, bk.adjusted_minutes, bk.closing_minutes] {
            let _ = write!(h, "<td>{}</td>", hours(v));
        }
        h += "</tr></tbody></table>";
        if bk.closing_minutes < 0 {
            h += "<div class=\"muted\">יתרה שלילית: בתקופה נוצלו יותר שעות ממה שנרשם בבנק עד סופה.</div>";
        }
        h += "</div>";
    }
    if banks.is_empty() {
        h += "<div class=\"muted\">לא הוגדר בנק שעות ללקוח או לפרויקט בתקופה הזאת.</div>";
    }
    h += "<h2>חיוב הלקוח</h2>";
    if t.final_amount.is_some() {
        let _ = write!(
            h,
            "<table><thead><tr><th>סכום לפני ויתור</th><th>סכום שנמחל</th><th>סכום סופי</th></tr></thead><tbody><tr><td>{}</td><td>{}</td><td>{}</td></tr></tbody></table>",
            money(t.amount_before_waiver.as_deref(), cur),
            money(t.waived_amount.as_deref(), cur),
            money(t.final_amount.as_deref(), cur)
        );
        if t.unpriced_minutes > 0 {
            let _ = write!(h, "<div class=\"muted\">לא כולל {} שעות חריגה שלבנק שלהן לא הוגדר תעריף.</div>", hours(t.unpriced_minutes));
        }
    } else if t.mixed_currency {
        h += "<div class=\"muted\">התעריפים במטבעות שונים, ולכן אין סכום כולל. הסכומים מופיעים ליד כל משימה.</div>";
    } else {
        h += "<div class=\"muted\">לא הוגדר תעריף, ולכן לא חושבו סכומים. השעות מתועדות במלואן.</div>";
    }
    if let Some(m) = &s.request.manual_total {
        let _ = write!(h, "<div>בגרסת הלקוח הוקלד סכום: {}</div>", money(Some(&m.amount), Some(&m.currency)));
    }
    h += &items_html(s, tz, cur);
    if !s.blockers.is_empty() || !s.next_steps.is_empty() {
        h += "<h2>חסמים והשלב הבא</h2><ul>";
        for x in s.blockers.iter().chain(s.next_steps.iter()) {
            let _ = write!(h, "<li>{}</li>", bdi(x));
        }
        h += "</ul>";
    }
    if let Some(n) = &s.request.note {
        let _ = write!(h, "<div class=\"note\">{}</div>", text(n));
    }
    h += "<div class=\"small\">מסמך זה אינו חשבונית מס ואינו קבלה. הוא מפרט עבודה, שעות ועלויות לפי הנתונים שתועדו, לשימוש פנימי בלבד.</div></body></html>";
    h
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_of_ai_tools_are_found_however_they_are_written() {
        for t in [
            "GPT4", "ChatGPT5", "gpt-5.2", "MyGPT", "Claude3", "Claude 4.5", "Gemini2.5", "ClaudeCode", "claude_code", "CLAUDE", "useClaude", "claudecode", "claude.ai", "GeminiPro", "Grok4", "DeepSeek", "deep seek R1",
            "Midjourney", "Perplexity", "Copilot", "Codex CLI", "Opus4.5", "sonnet 5", "AI", "חיבור AI לאתר", "OpenAI", "A.I.", "Llama 3", "LLMs", "o3-mini", "DALL-E", "Cursor",
            "קלוד", "קלאוד", "עם קלוד.", "בקלאוד", "ושבקלוד", "ג'מיני", "ג׳מיני", "גמיני", "צ'אט ג'יפיטי", "ג׳י-פי-טי", "דיפסיק", "מידג׳ורני", "פרפלקסיטי", "גרוק", "בינה מלאכותית", "הבינה המלאכותית", "בClaude", "Claudeים", "الذكاء الاصطناعي", "بالذكاء الاصطناعي", "ذكاء اصطناعي", "كلود كود", "جيميني",
        ] {
            assert!(names_ai(t), "{t}");
        }
    }

    #[test]
    fn ordinary_words_are_no_ai_tool() {
        for t in [
            "Email and domain", "Dubai", "main page", "maintenance", "philanthropic fund", "Claudette", "Claudia", "קלודיה", "קלאודפלייר", "Cloudflare", "cloud backup", "grokking", "cursors", "operations", "aim", "air", "said",
            "affable", "חבילת אייקונים", "מיני אתר", "גרוקר", "הקלדה", "מודל מחירים", "בינה", "Contact us", "AI5 module", "Gmail", "codexes", "3-mini", "לוגו חדש, גרסה 2",
        ] {
            assert!(!names_ai(t), "{t}");
        }
    }

    #[test]
    fn a_report_loads_nothing_and_runs_nothing() {
        for internal in [true, false] {
            let h = open(&Page { title: "t", number: "1", version: 1, color: "#112233", internal });
            let (policy, style) = (h.find("Content-Security-Policy").unwrap(), h.find("<style>").unwrap());
            assert!(policy < style && h.contains("content=\"default-src 'none'; img-src data:; font-src data:; style-src 'unsafe-inline'\""));
        }
    }
}
