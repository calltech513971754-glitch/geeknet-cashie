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

#[cfg(test)]
mod tests {
    use super::*;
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
