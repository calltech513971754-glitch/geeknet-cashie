//! Per-provider token usage normalization (spec §5).
//!
//! Every provider counts tokens differently. We never add all fields together blindly.
//! The canonical shape below is *inclusive*:
//!
//! * `input_total`  – every prompt token the provider processed, INCLUDING cache reads/writes.
//! * `cache_read`   – subset of `input_total` served from cache.
//! * `cache_write`  – subset of `input_total` written to cache.
//! * `output_total` – every generated token INCLUDING reasoning/thinking.
//! * `reasoning`    – subset of `output_total`.
//!
//! Field semantics per adapter are documented in docs/SOURCES.md with the date they were checked.

use serde::{Deserialize, Serialize};
use serde_json::Value;

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct NormalizedUsage {
    pub input_total: Option<u64>,
    pub cache_read: Option<u64>,
    pub cache_write: Option<u64>,
    pub output_total: Option<u64>,
    pub reasoning: Option<u64>,
}

impl NormalizedUsage {
    /// Total tokens, only when both sides are known. Unknown is not zero.
    pub fn total(&self) -> Option<u64> {
        Some(self.input_total? + self.output_total?)
    }
    /// Prompt tokens billed at the normal (uncached) input rate.
    pub fn input_uncached(&self) -> Option<u64> {
        let t = self.input_total?;
        Some(t.saturating_sub(self.cache_read.unwrap_or(0)).saturating_sub(self.cache_write.unwrap_or(0)))
    }
    pub fn is_empty(&self) -> bool {
        self.input_total.is_none() && self.output_total.is_none()
    }
    /// Keep whichever observation has more information. Used when the same request is
    /// reported by several sources or by cumulative streaming frames: we take the
    /// field-wise maximum instead of summing (sums double count).
    pub fn merge_max(&self, other: &NormalizedUsage) -> NormalizedUsage {
        fn m(a: Option<u64>, b: Option<u64>) -> Option<u64> {
            match (a, b) {
                (Some(x), Some(y)) => Some(x.max(y)),
                (x, None) => x,
                (None, y) => y,
            }
        }
        NormalizedUsage {
            input_total: m(self.input_total, other.input_total),
            cache_read: m(self.cache_read, other.cache_read),
            cache_write: m(self.cache_write, other.cache_write),
            output_total: m(self.output_total, other.output_total),
            reasoning: m(self.reasoning, other.reasoning),
        }
    }
}

fn u(v: &Value, path: &[&str]) -> Option<u64> {
    let mut cur = v;
    for p in path {
        cur = cur.get(*p)?;
    }
    match cur {
        Value::Number(n) => n.as_u64(),
        Value::String(s) => s.parse().ok(),
        _ => None,
    }
}

fn add(a: Option<u64>, b: Option<u64>) -> Option<u64> {
    match (a, b) {
        (None, None) => None,
        (x, y) => Some(x.unwrap_or(0) + y.unwrap_or(0)),
    }
}

/// Anthropic Messages API `usage`: `input_tokens` EXCLUDES cache reads and cache writes,
/// which are reported separately. `output_tokens` includes thinking tokens.
pub fn from_anthropic(usage: &Value) -> NormalizedUsage {
    let input = u(usage, &["input_tokens"]);
    let read = u(usage, &["cache_read_input_tokens"]);
    let write = u(usage, &["cache_creation_input_tokens"]);
    NormalizedUsage {
        input_total: input.map(|i| i + read.unwrap_or(0) + write.unwrap_or(0)),
        cache_read: read,
        cache_write: write,
        output_total: u(usage, &["output_tokens"]),
        reasoning: None, // not broken out by the API
    }
}

/// Claude Code OpenTelemetry `claude_code.api_request` event attributes.
/// Same split as the Anthropic API (input excludes cache read/creation).
pub fn from_claude_code_event(attrs: &Value) -> NormalizedUsage {
    let input = u(attrs, &["input_tokens"]);
    let read = u(attrs, &["cache_read_tokens"]);
    let write = u(attrs, &["cache_creation_tokens"]);
    NormalizedUsage {
        input_total: input.map(|i| i + read.unwrap_or(0) + write.unwrap_or(0)),
        cache_read: read,
        cache_write: write,
        output_total: u(attrs, &["output_tokens"]),
        reasoning: None,
    }
}

/// OpenAI Chat Completions: `prompt_tokens` INCLUDES `prompt_tokens_details.cached_tokens`;
/// `completion_tokens` INCLUDES `completion_tokens_details.reasoning_tokens`.
pub fn from_openai_chat(usage: &Value) -> NormalizedUsage {
    NormalizedUsage {
        input_total: u(usage, &["prompt_tokens"]),
        cache_read: u(usage, &["prompt_tokens_details", "cached_tokens"]),
        cache_write: None,
        output_total: u(usage, &["completion_tokens"]),
        reasoning: u(usage, &["completion_tokens_details", "reasoning_tokens"]),
    }
}

/// OpenAI Responses API: `input_tokens` INCLUDES `input_tokens_details.cached_tokens`;
/// `output_tokens` INCLUDES `output_tokens_details.reasoning_tokens`.
pub fn from_openai_responses(usage: &Value) -> NormalizedUsage {
    NormalizedUsage {
        input_total: u(usage, &["input_tokens"]),
        cache_read: u(usage, &["input_tokens_details", "cached_tokens"]),
        cache_write: None,
        output_total: u(usage, &["output_tokens"]),
        reasoning: u(usage, &["output_tokens_details", "reasoning_tokens"]),
    }
}

/// Gemini `usageMetadata`: `promptTokenCount` INCLUDES `cachedContentTokenCount`;
/// `thoughtsTokenCount` is SEPARATE from `candidatesTokenCount`
/// (totalTokenCount = prompt + toolUsePrompt + thoughts + candidates).
pub fn from_gemini(meta: &Value) -> NormalizedUsage {
    let prompt = u(meta, &["promptTokenCount"]);
    let tool = u(meta, &["toolUsePromptTokenCount"]);
    let cand = u(meta, &["candidatesTokenCount"]);
    let thoughts = u(meta, &["thoughtsTokenCount"]);
    NormalizedUsage {
        input_total: if prompt.is_some() { add(prompt, tool) } else { None },
        cache_read: u(meta, &["cachedContentTokenCount"]),
        cache_write: None,
        output_total: if cand.is_some() || thoughts.is_some() { add(cand, thoughts) } else { None },
        reasoning: thoughts,
    }
}

/// xAI chat completions: OpenAI-shaped, but per the documented example
/// `completion_tokens` EXCLUDES `reasoning_tokens` (total = prompt + completion + reasoning).
/// `prompt_tokens` includes `cached_tokens`.
pub fn from_xai_chat(usage: &Value) -> NormalizedUsage {
    let completion = u(usage, &["completion_tokens"]);
    let reasoning = u(usage, &["completion_tokens_details", "reasoning_tokens"]);
    NormalizedUsage {
        input_total: u(usage, &["prompt_tokens"]),
        cache_read: u(usage, &["prompt_tokens_details", "cached_tokens"]),
        cache_write: None,
        output_total: if completion.is_some() { add(completion, reasoning) } else { None },
        reasoning,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn anthropic_cache_is_added_not_double_counted() {
        let n = from_anthropic(&json!({"input_tokens": 100, "cache_read_input_tokens": 900, "cache_creation_input_tokens": 50, "output_tokens": 20}));
        assert_eq!(n.input_total, Some(1050));
        assert_eq!(n.input_uncached(), Some(100));
        assert_eq!(n.total(), Some(1070));
    }

    #[test]
    fn openai_cached_and_reasoning_are_subsets() {
        let n = from_openai_chat(&json!({"prompt_tokens": 1000, "prompt_tokens_details": {"cached_tokens": 800}, "completion_tokens": 300, "completion_tokens_details": {"reasoning_tokens": 200}}));
        assert_eq!(n.input_total, Some(1000));
        assert_eq!(n.input_uncached(), Some(200));
        assert_eq!(n.output_total, Some(300));
        assert_eq!(n.total(), Some(1300));
        let r = from_openai_responses(&json!({"input_tokens": 10, "input_tokens_details": {"cached_tokens": 4}, "output_tokens": 7, "output_tokens_details": {"reasoning_tokens": 5}}));
        assert_eq!(r.total(), Some(17));
    }

    #[test]
    fn gemini_thoughts_are_separate_from_candidates() {
        let n = from_gemini(&json!({"promptTokenCount": 100, "cachedContentTokenCount": 60, "candidatesTokenCount": 10, "thoughtsTokenCount": 25, "totalTokenCount": 135}));
        assert_eq!(n.output_total, Some(35));
        assert_eq!(n.total(), Some(135));
        assert_eq!(n.input_uncached(), Some(40));
    }

    #[test]
    fn xai_reasoning_separate_matches_documented_example() {
        let n = from_xai_chat(&json!({"prompt_tokens": 32, "completion_tokens": 9, "total_tokens": 135, "prompt_tokens_details": {"cached_tokens": 6}, "completion_tokens_details": {"reasoning_tokens": 94}}));
        assert_eq!(n.total(), Some(135));
    }

    #[test]
    fn missing_is_unknown_not_zero() {
        let n = from_openai_chat(&json!({}));
        assert_eq!(n.total(), None);
        assert!(n.is_empty());
        let half = from_openai_chat(&json!({"prompt_tokens": 5}));
        assert_eq!(half.total(), None);
    }

    #[test]
    fn merge_max_does_not_sum_cumulative_frames() {
        let a = from_openai_chat(&json!({"prompt_tokens": 100, "completion_tokens": 10}));
        let b = from_openai_chat(&json!({"prompt_tokens": 100, "completion_tokens": 40}));
        let m = a.merge_max(&b).merge_max(&a);
        assert_eq!(m.total(), Some(140));
    }
}
