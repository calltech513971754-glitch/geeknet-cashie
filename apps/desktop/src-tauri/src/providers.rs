//! Connection checks per provider. Defaults use endpoints that list metadata and do not
//! run a model (no token charge). Endpoints checked against official docs on 2026-12-11;
//! see docs/SOURCES.md. A successful check proves the key is valid, not that usage/billing
//! can be read: that needs an admin-scoped key where the provider offers one.

use serde::Serialize;

#[derive(Debug, Clone, Serialize)]
pub struct CheckResult {
    pub status: &'static str,
    pub detail_he: String,
    pub http_status: Option<u16>,
    pub paid_call: bool,
}

pub struct CheckSpec {
    pub url: String,
    pub headers: Vec<(&'static str, String)>,
    pub what_he: &'static str,
}

pub fn spec(provider: &str, kind: &str, key: &str) -> Option<CheckSpec> {
    Some(match (provider, kind) {
        ("anthropic", "api") => CheckSpec {
            url: "https://api.anthropic.com/v1/models".into(),
            headers: vec![("x-api-key", key.into()), ("anthropic-version", "2023-06-01".into())],
            what_he: "רשימת מודלים (ללא קריאת מודל)",
        },
        ("anthropic", "admin") => CheckSpec {
            url: "https://api.anthropic.com/v1/organizations/usage_report/messages?starting_at=2026-01-01T00:00:00Z&limit=1".into(),
            headers: vec![("x-api-key", key.into()), ("anthropic-version", "2023-06-01".into())],
            what_he: "קריאת דוח usage ארגוני (Admin API)",
        },
        ("openai", "api") => CheckSpec {
            url: "https://api.openai.com/v1/models".into(),
            headers: vec![("authorization", format!("Bearer {key}"))],
            what_he: "רשימת מודלים (ללא קריאת מודל)",
        },
        ("openai", "admin") => CheckSpec {
            url: "https://api.openai.com/v1/organization/costs?start_time=1767225600&limit=1".into(),
            headers: vec![("authorization", format!("Bearer {key}"))],
            what_he: "קריאת עלויות ארגון (Admin key)",
        },
        ("google", "api") => CheckSpec {
            url: "https://generativelanguage.googleapis.com/v1beta/models?pageSize=1".into(),
            headers: vec![("x-goog-api-key", key.into())],
            what_he: "רשימת מודלים של Gemini API (ללא קריאת מודל)",
        },
        ("xai", "api") => CheckSpec {
            url: "https://api.x.ai/v1/api-key".into(),
            headers: vec![("authorization", format!("Bearer {key}"))],
            what_he: "פרטי המפתח (ללא קריאת מודל)",
        },
        _ => return None,
    })
}

pub fn classify(status: u16, what_he: &str) -> CheckResult {
    let (st, d) = match status {
        200..=299 => ("connected", format!("אומת: {what_he}")),
        401 => ("reauth_required", "המפתח נדחה (401). יש להזין מפתח תקין".to_string()),
        403 => ("missing_permission", "למפתח אין הרשאה לפעולה זו (403)".to_string()),
        404 => ("missing_permission", "הנקודה לא זמינה לחשבון/מפתח זה (404)".to_string()),
        429 => ("delayed", "מגבלת קצב (429). נסה שוב מאוחר יותר".to_string()),
        s => ("error", format!("תשובה לא צפויה מהספק: HTTP {s}")),
    };
    CheckResult { status: st, detail_he: d, http_status: Some(status), paid_call: false }
}

pub async fn check(provider: &str, kind: &str, key: &str) -> CheckResult {
    let Some(s) = spec(provider, kind, key) else {
        return CheckResult {
            status: "unverified",
            detail_he: match kind {
                "subscription" => "לחשבון מנוי אין API רשמי לאימות. מידע יגיע רק מהתוסף בעמודים מאושרים".into(),
                "cli" => "כלי CLI מאומת בנפרד אצל המשתמש. החיבור מאומת כשמגיעה טלמטריה".into(),
                _ => "אין בדיקת חיבור רשמית לסוג חשבון זה".into(),
            },
            http_status: None,
            paid_call: false,
        };
    };
    let client = match reqwest::Client::builder().timeout(std::time::Duration::from_secs(15)).build() {
        Ok(c) => c,
        Err(e) => return CheckResult { status: "error", detail_he: format!("שגיאת לקוח HTTP: {e}"), http_status: None, paid_call: false },
    };
    let mut req = client.get(&s.url);
    for (k, v) in &s.headers {
        req = req.header(*k, v);
    }
    match req.send().await {
        Ok(r) => classify(r.status().as_u16(), s.what_he),
        Err(e) => CheckResult {
            status: "error",
            detail_he: format!("אין חיבור לספק: {}", geeknet_core::redact::redact(&e.to_string())),
            http_status: None,
            paid_call: false,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn statuses_never_claim_connected_without_2xx() {
        assert_eq!(classify(200, "x").status, "connected");
        for s in [401, 403, 404, 429, 500] {
            assert_ne!(classify(s, "x").status, "connected");
        }
    }
    #[test]
    fn subscription_has_no_fake_check() {
        assert!(spec("openai", "subscription", "k").is_none());
        assert!(spec("google", "admin", "k").is_none());
    }
}
