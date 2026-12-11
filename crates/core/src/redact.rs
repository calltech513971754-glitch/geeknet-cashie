//! Secret redaction applied before anything is logged, exported or stored as raw text (spec §12).

use regex::Regex;
use std::sync::OnceLock;

fn patterns() -> &'static [(Regex, &'static str)] {
    static P: OnceLock<Vec<(Regex, &'static str)>> = OnceLock::new();
    P.get_or_init(|| {
        vec![
            // Provider key shapes (Anthropic sk-ant-, OpenAI sk-/sk-proj-, xAI xai-, Google AIza)
            (Regex::new(r"sk-ant-[A-Za-z0-9_\-]{8,}").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"sk-(?:proj-|admin-)?[A-Za-z0-9_\-]{16,}").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"xai-[A-Za-z0-9_\-]{16,}").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"AIza[0-9A-Za-z_\-]{30,}").unwrap(), "[REDACTED_KEY]"),
            (Regex::new(r"gh[pousr]_[A-Za-z0-9]{20,}").unwrap(), "[REDACTED_KEY]"),
            // Authorization headers
            (Regex::new(r"(?i)(authorization\s*[:=]\s*)(bearer|basic)\s+[A-Za-z0-9._~+/=\-]+").unwrap(), "${1}${2} [REDACTED]"),
            (Regex::new(r"(?i)((?:x-api-key|x-goog-api-key|api-key)\s*[:=]\s*)[^\s,;&]+").unwrap(), "${1}[REDACTED]"),
            // Query string secrets
            (Regex::new(r"(?i)([?&](?:key|api_key|apikey|token|access_token|secret|sig|signature)=)[^&#\s]+").unwrap(), "${1}[REDACTED]"),
            // Cookies
            (Regex::new(r"(?i)(cookie\s*[:=]\s*)[^\r\n]+").unwrap(), "${1}[REDACTED]"),
        ]
    })
}

/// Remove secrets from arbitrary text (URLs, headers, stack traces, CSV cells).
pub fn redact(input: &str) -> String {
    let mut out = input.to_string();
    for (re, rep) in patterns() {
        out = re.replace_all(&out, *rep).into_owned();
    }
    out
}

/// Strip query string and userinfo from a URL; keep scheme://host:port/path only.
pub fn sanitize_url(url: &str) -> String {
    let no_frag = url.split('#').next().unwrap_or("");
    let no_query = no_frag.split('?').next().unwrap_or("");
    match no_query.split_once("://") {
        Some((scheme, rest)) => {
            let (authority, path) = match rest.find('/') {
                Some(i) => (&rest[..i], &rest[i..]),
                None => (rest, ""),
            };
            let host = authority.rsplit('@').next().unwrap_or(authority);
            format!("{scheme}://{host}{path}")
        }
        None => redact(no_query),
    }
}

/// Non-reversible short fingerprint of a key, for display only ("…a1b2c3").
pub fn key_fingerprint(key: &str) -> String {
    use sha2::{Digest, Sha256};
    let h = Sha256::digest(key.as_bytes());
    format!("fp:{}", &hex::encode(h)[..8])
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn redacts_keys_headers_urls() {
        let s = "Authorization: Bearer abc.def-123 key sk-ant-api03-AAAAAAAAAAAAAAA and sk-proj-ABCDEFGHIJKLMNOPQRSTU xai-ABCDEFGHIJKLMNOPQRS https://x.com/v1?key=AIzaSECRET&x=1";
        let r = redact(s);
        assert!(!r.contains("abc.def-123"));
        assert!(!r.contains("sk-ant-api03"));
        assert!(!r.contains("ABCDEFGHIJKLMNOPQRSTU"));
        assert!(!r.contains("AIzaSECRET"));
        assert!(r.contains("x=1"));
    }
    #[test]
    fn sanitize_url_drops_query_and_userinfo() {
        assert_eq!(sanitize_url("https://user:pw@api.x.ai:443/v1/chat?key=s#f"), "https://api.x.ai:443/v1/chat");
    }
    #[test]
    fn fingerprint_is_not_the_key() {
        let f = key_fingerprint("sk-test-123");
        assert!(f.starts_with("fp:") && !f.contains("sk-test"));
    }
}
