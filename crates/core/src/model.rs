//! Shared domain types. Missing values are `None` ("unknown"), never zero.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    Anthropic,
    OpenAi,
    Google,
    Xai,
}

impl Provider {
    pub fn as_str(&self) -> &'static str {
        match self {
            Provider::Anthropic => "anthropic",
            Provider::OpenAi => "openai",
            Provider::Google => "google",
            Provider::Xai => "xai",
        }
    }
    pub fn parse(s: &str) -> Option<Self> {
        Some(match s {
            "anthropic" => Provider::Anthropic,
            "openai" => Provider::OpenAi,
            "google" => Provider::Google,
            "xai" => Provider::Xai,
            _ => return None,
        })
    }
    pub const ALL: [Provider; 4] = [Provider::Anthropic, Provider::OpenAi, Provider::Google, Provider::Xai];
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Channel {
    Api,
    Cli,
    Browser,
    Desktop,
    Remote,
}

impl Channel {
    pub fn as_str(&self) -> &'static str {
        match self {
            Channel::Api => "api",
            Channel::Cli => "cli",
            Channel::Browser => "browser",
            Channel::Desktop => "desktop",
            Channel::Remote => "remote",
        }
    }
}

/// How trustworthy a number is. Shown next to every figure in the UI.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Certainty {
    Reported,
    Estimated,
    Partial,
    Unknown,
    Unsupported,
}

/// Cost provenance: billed by provider, estimated from a dated price catalog, or unknown.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum CostState {
    ReportedBilling,
    Estimate,
    Unknown,
}

/// Lifecycle of a managed activity / stop request (spec §9).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum RunState {
    Running,
    StopRequested,
    CancelledLocally,
    CancellationConfirmed,
    Completed,
    Failed,
    Unknown,
}

impl RunState {
    pub fn as_str(&self) -> &'static str {
        match self {
            RunState::Running => "running",
            RunState::StopRequested => "stop_requested",
            RunState::CancelledLocally => "cancelled_locally",
            RunState::CancellationConfirmed => "cancellation_confirmed",
            RunState::Completed => "completed",
            RunState::Failed => "failed",
            RunState::Unknown => "unknown",
        }
    }
    pub fn parse(s: &str) -> Self {
        match s {
            "running" => RunState::Running,
            "stop_requested" => RunState::StopRequested,
            "cancelled_locally" => RunState::CancelledLocally,
            "cancellation_confirmed" => RunState::CancellationConfirmed,
            "completed" => RunState::Completed,
            "failed" => RunState::Failed,
            _ => RunState::Unknown,
        }
    }
    /// Allowed transitions. A finished state never goes back to running (no silent restart).
    pub fn can_transition_to(&self, next: RunState) -> bool {
        use RunState::*;
        matches!(
            (self, next),
            (Running, StopRequested)
                | (Running, Completed)
                | (Running, Failed)
                | (Running, Unknown)
                | (StopRequested, CancelledLocally)
                | (StopRequested, CancellationConfirmed)
                | (StopRequested, Completed)
                | (StopRequested, Failed)
                | (StopRequested, Unknown)
                | (CancelledLocally, CancellationConfirmed)
                | (Unknown, Completed)
                | (Unknown, Failed)
                | (Unknown, StopRequested)
        )
    }
}

/// One observation of a request from one source (gateway, telemetry, log, extension...).
/// Several observations may describe the same canonical request.
#[derive(Debug, Clone, Default, Serialize, Deserialize)]
pub struct Observation {
    pub source: String,
    /// Unique id of this event inside its source (used for idempotent ingest).
    pub source_event_id: String,
    pub provider: Option<String>,
    pub provider_request_id: Option<String>,
    pub correlation_id: Option<String>,
    pub channel: Option<String>,
    pub machine: Option<String>,
    pub os_user: Option<String>,
    pub account_id: Option<String>,
    pub project: Option<String>,
    pub session_id: Option<String>,
    pub agent: Option<String>,
    pub parent_agent: Option<String>,
    pub pid: Option<u32>,
    pub model_requested: Option<String>,
    pub model_reported: Option<String>,
    pub model_displayed: Option<String>,
    pub started_at: Option<String>,
    pub ended_at: Option<String>,
    pub latency_ms: Option<u64>,
    pub status: Option<String>,
    pub usage: crate::usage::NormalizedUsage,
    /// Minimal raw usage JSON (no prompt content) to audit normalization.
    pub raw_usage: Option<String>,
    /// Cost the source itself reported (e.g. Claude Code `cost_usd`), in USD as a decimal string.
    pub source_cost_usd: Option<String>,
    pub destination_host: Option<String>,
    pub event_time: Option<String>,
    /// For streaming/cumulative sources: true when this observation carries final totals.
    pub is_final: bool,
    pub demo: bool,
}
