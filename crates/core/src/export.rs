//! CSV export with formula-injection protection (spec §16).

use crate::redact::redact;

/// Escape one CSV cell: neutralise spreadsheet formulas, quote, redact secrets.
pub fn csv_cell(v: &str) -> String {
    let mut s = redact(v);
    if s.starts_with(['=', '+', '-', '@', '\t', '\r']) {
        s.insert(0, '\'');
    }
    if s.contains([',', '"', '\n', '\r']) || s.starts_with('\'') {
        format!("\"{}\"", s.replace('"', "\"\""))
    } else {
        s
    }
}

/// Build a UTF-8 CSV (with BOM so Excel shows Hebrew correctly).
pub fn to_csv(headers: &[&str], rows: &[Vec<String>]) -> String {
    let mut out = String::from("\u{feff}");
    out.push_str(&headers.iter().map(|h| csv_cell(h)).collect::<Vec<_>>().join(","));
    out.push_str("\r\n");
    for r in rows {
        out.push_str(&r.iter().map(|c| csv_cell(c)).collect::<Vec<_>>().join(","));
        out.push_str("\r\n");
    }
    out
}

/// A table that a screen shows, as CSV. Every cell is protected as above; the size is limited.
pub fn table_csv(headers: &[String], rows: &[Vec<String>]) -> Result<String, String> {
    let all = || std::iter::once(headers).chain(rows.iter().map(Vec::as_slice));
    if headers.is_empty() || headers.len() > 30 || rows.len() > 50_000 || all().any(|r| r.len() != headers.len() || r.iter().any(|c| c.chars().count() > 2_000)) {
        return Err("the table is empty, uneven or too large".into());
    }
    Ok(to_csv(&headers.iter().map(String::as_str).collect::<Vec<_>>(), rows))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn a_table_from_a_screen_is_protected_and_limited() {
        let own = |v: &[&str]| v.iter().map(|x| x.to_string()).collect::<Vec<_>>();
        assert_eq!(table_csv(&own(&["שם", "עלות"]), &[own(&["=1+1", "1.50"])]).unwrap(), "\u{feff}שם,עלות\r\n\"'=1+1\",1.50\r\n");
        assert!(table_csv(&own(&["a"]), &[own(&["1", "2"])]).is_err() && table_csv(&[], &[]).is_err());
        assert!(table_csv(&own(&["a"]), &[vec!["x".repeat(2_001)]]).is_err());
    }
    #[test]
    fn formula_injection_neutralised() {
        assert_eq!(csv_cell("=HYPERLINK(\"x\")"), "\"'=HYPERLINK(\"\"x\"\")\"");
        assert_eq!(csv_cell("@SUM(A1)"), "\"'@SUM(A1)\"");
        assert_eq!(csv_cell("Sonnet"), "Sonnet");
    }
    #[test]
    fn csv_has_bom_and_hebrew() {
        let c = to_csv(&["ספק"], &[vec!["קלוד, בדיקה".into()]]);
        assert!(c.starts_with('\u{feff}'));
        assert!(c.contains("\"קלוד, בדיקה\""));
    }
}
