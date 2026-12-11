//! Deterministic anomaly rules (spec §10). No AI model is called.
//! Each alert carries evidence, window, threshold, certainty and a suggested action.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct AnomalyAlert {
    pub rule: String,
    pub severity: String,
    pub title_he: String,
    pub evidence: String,
    pub window_secs: i64,
    pub threshold: String,
    pub certainty: String,
    pub suggested_action_he: String,
}

/// Lightweight request facts used by the rules.
#[derive(Debug, Clone)]
pub struct ReqFact {
    pub ts: i64,
    pub session: Option<String>,
    pub fingerprint: Option<String>,
    pub status: Option<String>,
    pub input_total: Option<u64>,
    pub cache_read: Option<u64>,
}

#[derive(Debug, Clone)]
pub struct Rules {
    pub window_secs: i64,
    pub retry_threshold: usize,
    pub repeat_threshold: usize,
    pub large_context_tokens: u64,
    pub low_cache_ratio: f64,
    pub rate_spike_factor: f64,
}

impl Default for Rules {
    fn default() -> Self {
        Rules { window_secs: 300, retry_threshold: 5, repeat_threshold: 4, large_context_tokens: 100_000, low_cache_ratio: 0.2, rate_spike_factor: 3.0 }
    }
}

pub fn evaluate(rules: &Rules, now: i64, facts: &[ReqFact]) -> Vec<AnomalyAlert> {
    let mut out = vec![];
    let recent: Vec<&ReqFact> = facts.iter().filter(|f| now - f.ts <= rules.window_secs && f.ts <= now).collect();

    // 1. many errors/retries in window
    let errs = recent.iter().filter(|f| matches!(f.status.as_deref(), Some("error") | Some("retry") | Some("failed"))).count();
    if errs >= rules.retry_threshold {
        out.push(AnomalyAlert {
            rule: "retry_storm".into(),
            severity: "warning".into(),
            title_he: "ריבוי שגיאות וניסיונות חוזרים".into(),
            evidence: format!("{errs} בקשות שנכשלו/נוסו מחדש"),
            window_secs: rules.window_secs,
            threshold: format!(">= {}", rules.retry_threshold),
            certainty: "reported".into(),
            suggested_action_he: "בדוק לולאת סוכן או תקלה אצל הספק; שקול עצירת הפעילות המנוהלת".into(),
        });
    }

    // 2. repeated identical (sanitised) fingerprints
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for f in &recent {
        if let Some(fp) = f.fingerprint.as_deref() {
            *counts.entry(fp).or_default() += 1;
        }
    }
    if let Some((fp, n)) = counts.into_iter().filter(|(_, n)| *n >= rules.repeat_threshold).max_by_key(|(_, n)| *n) {
        out.push(AnomalyAlert {
            rule: "repeated_request".into(),
            severity: "warning".into(),
            title_he: "בקשות חוזרות זהות".into(),
            evidence: format!("{n} בקשות עם טביעה {fp}"),
            window_secs: rules.window_secs,
            threshold: format!(">= {}", rules.repeat_threshold),
            certainty: "estimated".into(),
            suggested_action_he: "בדוק אם סוכן חוזר על אותה בקשה".into(),
        });
    }

    // 3. large context resent with low cache ratio (only when cache data exists)
    let big: Vec<_> = recent.iter().filter(|f| f.input_total.unwrap_or(0) >= rules.large_context_tokens && f.cache_read.is_some()).collect();
    if big.len() >= 2 {
        let inp: u64 = big.iter().map(|f| f.input_total.unwrap_or(0)).sum();
        let cached: u64 = big.iter().map(|f| f.cache_read.unwrap_or(0)).sum();
        let ratio = cached as f64 / inp as f64;
        if ratio < rules.low_cache_ratio {
            out.push(AnomalyAlert {
                rule: "low_cache_large_context".into(),
                severity: "info".into(),
                title_he: "הקשר גדול נשלח שוב עם מעט cache".into(),
                evidence: format!("{} בקשות, יחס cache {:.0}%", big.len(), ratio * 100.0),
                window_secs: rules.window_secs,
                threshold: format!("< {:.0}%", rules.low_cache_ratio * 100.0),
                certainty: "reported".into(),
                suggested_action_he: "צריכה גבוהה אינה בהכרח בזבוז; בדוק אם ניתן לנצל prompt caching".into(),
            });
        }
    }

    // 4. rate spike vs the previous window
    let prev = facts.iter().filter(|f| f.ts < now - rules.window_secs && f.ts >= now - 2 * rules.window_secs).count();
    if prev >= 3 && (recent.len() as f64) >= rules.rate_spike_factor * prev as f64 {
        out.push(AnomalyAlert {
            rule: "rate_spike".into(),
            severity: "info".into(),
            title_he: "קפיצה בקצב הבקשות".into(),
            evidence: format!("{} בקשות לעומת {} בחלון הקודם", recent.len(), prev),
            window_secs: rules.window_secs,
            threshold: format!("x{}", rules.rate_spike_factor),
            certainty: "reported".into(),
            suggested_action_he: "בדוק מקביליות סוכנים".into(),
        });
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(ts: i64, status: &str, fp: Option<&str>) -> ReqFact {
        ReqFact { ts, session: None, fingerprint: fp.map(Into::into), status: Some(status.into()), input_total: None, cache_read: None }
    }
    #[test]
    fn detects_retry_storm_and_repeats() {
        let facts: Vec<_> = (0..6).map(|i| f(1000 + i, "error", Some("abc"))).collect();
        let a = evaluate(&Rules::default(), 1010, &facts);
        assert!(a.iter().any(|x| x.rule == "retry_storm"));
        assert!(a.iter().any(|x| x.rule == "repeated_request"));
    }
    #[test]
    fn quiet_traffic_has_no_alerts() {
        let facts = vec![f(1000, "ok", Some("a")), f(1001, "ok", Some("b"))];
        assert!(evaluate(&Rules::default(), 1010, &facts).is_empty());
    }
    #[test]
    fn low_cache_needs_cache_data() {
        let mut a = f(1000, "ok", None);
        a.input_total = Some(200_000);
        let facts = vec![a.clone(), a.clone()];
        assert!(evaluate(&Rules::default(), 1010, &facts).is_empty());
        a.cache_read = Some(0);
        let facts = vec![a.clone(), a];
        assert!(evaluate(&Rules::default(), 1010, &facts).iter().any(|x| x.rule == "low_cache_large_context"));
    }
}
