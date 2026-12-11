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
    /// input + output tokens when both are known; `None` when unknown (never counted as 0).
    pub tokens_total: Option<u64>,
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

/// Runaway / loop detection for ONE agent run (the popup with the siren).
/// Deterministic: a loop is flagged only on concrete evidence in the window.
#[derive(Debug, Clone, Serialize, Deserialize, PartialEq)]
pub struct LoopSignal {
    pub rule: String,
    pub evidence_he: String,
    pub evidence_en: String,
}

#[derive(Debug, Clone)]
pub struct LoopRules {
    pub window_secs: i64,
    /// identical request fingerprint (provider|model|input size) this many times = loop
    pub repeat_threshold: usize,
    /// failed / retried requests in the window
    pub error_threshold: usize,
    /// known tokens burned in the window; 0 disables the rule
    pub burn_tokens: u64,
}

impl Default for LoopRules {
    fn default() -> Self {
        LoopRules { window_secs: 300, repeat_threshold: 4, error_threshold: 5, burn_tokens: 1_000_000 }
    }
}

pub fn detect_loop(rules: &LoopRules, now: i64, facts: &[ReqFact]) -> Vec<LoopSignal> {
    let mut out = vec![];
    let recent: Vec<&ReqFact> = facts.iter().filter(|f| now - f.ts <= rules.window_secs && f.ts <= now).collect();
    let mins = (rules.window_secs / 60).max(1);
    let mut counts = std::collections::HashMap::<&str, usize>::new();
    for f in &recent {
        if let Some(fp) = f.fingerprint.as_deref() {
            *counts.entry(fp).or_default() += 1;
        }
    }
    if let Some(n) = counts.values().copied().filter(|n| *n >= rules.repeat_threshold).max() {
        out.push(LoopSignal {
            rule: "repeated_request".into(),
            evidence_he: format!("אותה בקשה נשלחה {n} פעמים ב־{mins} הדקות האחרונות"),
            evidence_en: format!("The same request was sent {n} times in the last {mins} min"),
        });
    }
    let errs = recent.iter().filter(|f| matches!(f.status.as_deref(), Some("error") | Some("retry") | Some("failed"))).count();
    if errs >= rules.error_threshold {
        out.push(LoopSignal {
            rule: "retry_storm".into(),
            evidence_he: format!("{errs} בקשות נכשלו או נוסו מחדש ב־{mins} הדקות האחרונות"),
            evidence_en: format!("{errs} failed or retried requests in the last {mins} min"),
        });
    }
    if rules.burn_tokens > 0 {
        let burned: u64 = recent.iter().filter_map(|f| f.tokens_total).sum();
        if burned >= rules.burn_tokens {
            out.push(LoopSignal {
                rule: "token_burn".into(),
                evidence_he: format!("{burned} טוקנים ב־{mins} הדקות האחרונות (סף {})", rules.burn_tokens),
                evidence_en: format!("{burned} tokens in the last {mins} min (threshold {})", rules.burn_tokens),
            });
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    fn f(ts: i64, status: &str, fp: Option<&str>) -> ReqFact {
        ReqFact { ts, session: None, fingerprint: fp.map(Into::into), status: Some(status.into()), input_total: None, cache_read: None, tokens_total: None }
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
    fn loop_detection_rules() {
        let r = LoopRules::default();
        // quiet run: nothing
        assert!(detect_loop(&r, 1010, &[f(1000, "ok", Some("a")), f(1001, "ok", Some("b"))]).is_empty());
        // same request 4 times = loop
        let rep: Vec<_> = (0..4).map(|i| f(1000 + i, "ok", Some("same"))).collect();
        assert_eq!(detect_loop(&r, 1010, &rep)[0].rule, "repeated_request");
        // old events outside the window are ignored
        assert!(detect_loop(&r, 1000 + 301 + 3, &rep).is_empty());
        // token burn counts only known tokens; unknown is not 0-filled into a fake total
        let mut big = f(1000, "ok", Some("x"));
        big.tokens_total = Some(600_000);
        let mut unk = f(1001, "ok", Some("y"));
        unk.tokens_total = None;
        assert!(detect_loop(&r, 1010, &[big.clone(), unk.clone()]).is_empty());
        let mut big2 = big.clone();
        big2.fingerprint = Some("z".into());
        let s = detect_loop(&r, 1010, &[big, big2, unk]);
        assert!(s.iter().any(|x| x.rule == "token_burn"));
        // burn rule can be disabled
        let off = LoopRules { burn_tokens: 0, ..LoopRules::default() };
        let mut b = f(1000, "ok", None);
        b.tokens_total = Some(5_000_000);
        assert!(detect_loop(&off, 1010, &[b]).is_empty());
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
