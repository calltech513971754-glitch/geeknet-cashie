export type ProviderId = "anthropic" | "openai" | "google" | "xai";

export interface Usage {
  input_total: number | null;
  cache_read: number | null;
  cache_write: number | null;
  output_total: number | null;
  reasoning: number | null;
}

export interface RequestRow {
  id: string;
  provider: string | null;
  provider_request_id: string | null;
  channel: string | null;
  machine: string | null;
  account_id: string | null;
  project: string | null;
  session_id: string | null;
  agent: string | null;
  parent_agent: string | null;
  model_requested: string | null;
  model_reported: string | null;
  model_displayed: string | null;
  status: string | null;
  usage: Usage;
  cost_amount: string | null;
  cost_currency: string | null;
  cost_state: "estimate" | "reported_billing" | "unknown" | string;
  cost_source: string | null;
  match_certainty: string;
  destination_host: string | null;
  first_seen_at: string;
  last_seen_at: string;
  observation_count: number;
  demo: boolean;
  /** Conversation name from Claude Code's status line; null = not known. */
  session_name?: string | null;
  /** Sign-in e-mail of the subscription, from telemetry; null = not known. */
  account_label?: string | null;
  /** Name the user gave the project folder; null = show the detected folder name. */
  project_label?: string | null;
  /** Conversation this row is shown under (session id, "req:<id>", or the one it was merged into). */
  group_key?: string | null;
}

export interface PlanWindow {
  window: "five_hour" | "seven_day" | "spend_limit" | string;
  used_percentage: number | null;
  remaining_percentage: number | null;
  resets_at: string | null;
  reset_since_report: boolean;
  used_usd: string | null;
  limit_usd: string | null;
  observed_at: string;
  tokens_in_window: number | null;
  requests_in_window: number | null;
  requests_without_tokens: number | null;
  /** Tokens counted here inside the window, per model (not a per-model quota). */
  by_model?: ModelUsage[];
}

export interface ModelUsage {
  model: string | null;
  tokens: number;
  requests: number;
  requests_without_tokens: number;
  share_percentage: number | null;
}

export interface PlanAccountUsage {
  provider: string;
  account_id: string | null;
  account_label: string | null;
  organization_id: string | null;
  sessions: number;
  last_session_name: string | null;
  windows: PlanWindow[];
  /** Duet's own meter, read from claude.ai's usage page (set by `tidyPlan`): this week, and the 24-hour cap if there is one. */
  duet?: { week: PlanWindow; day: PlanWindow | null };
  /** Whose subscription it is, from what the user entered in Subscriptions (not reported by the provider). */
  owner_name?: string | null;
  owner_email?: string | null;
  source: string;
  /** Counted by this app in the last 7 days (our own count, not a quota). */
  tokens_7d?: number;
  requests_7d?: number;
  requests_without_tokens_7d?: number;
  /** Our own count since the 1st of this month (null when the account is unknown). */
  tokens_month?: number | null;
  requests_month?: number | null;
  /** Price and extensions the user entered for this subscription. */
  extra?: PlanExtra | null;
  /** Signed in with this account on this computer now? null = the tool did not say. */
  connected?: boolean | null;
  /** Plan word as the tool reported it. */
  plan?: string | null;
  /** Resets saved in the account (Codex only). null = not reported. */
  resets?: import("./resets").SavedResets | null;
  /** Tokens of the whole account this month by the maker, all computers (Codex only). */
  month_tokens_maker?: number | null;
  /** This month's requests counted here: real API cost and the subscription estimate apart. */
  month?: import("./bizApi").ConvSum | null;
}

export interface PlanExtension { at: string; amount: string; note: string | null }
export interface PlanExtra { monthly_price: string | null; currency: string | null; extensions: PlanExtension[] }

export interface ProviderSummary {
  provider: string;
  requests: number;
  cost_known: string | null;
  requests_without_cost: number;
  tokens_known: number | null;
  requests_without_tokens: number;
}

export interface Summary {
  since: string;
  requests: number;
  cost_known: string | null;
  requests_without_cost: number;
  tokens_known: number | null;
  requests_without_tokens: number;
  active_runs: number;
  open_alerts: number;
  by_provider: ProviderSummary[];
}

export interface Account {
  id: string;
  provider: ProviderId;
  kind: "subscription" | "api" | "admin" | "cli";
  display_name: string;
  status: string;
  key_ref: string | null;
  key_fingerprint: string | null;
  last_check_at: string | null;
  last_check_detail: string | null;
}

export interface Budget {
  id: number;
  name: string;
  scope_kind: string;
  scope_value: string | null;
  period: "day" | "month";
  limit_amount: string;
  currency: string;
  thresholds: number[];
  hard_block: boolean;
}

export interface BudgetStatus {
  budget: Budget;
  spent_known: string;
  reserved: string;
  requests_without_cost: number;
  percent: number | null;
  crossed_thresholds: number[];
}

export interface AlertRow {
  id: number;
  rule: string;
  severity: string;
  title: string;
  evidence: string;
  window_secs: number | null;
  threshold: string | null;
  certainty: string | null;
  suggested_action: string | null;
  created_at: string;
  acknowledged: boolean;
}

export interface ManagedRun {
  id: string;
  label: string;
  provider: string | null;
  project: string | null;
  command: string;
  pid: number | null;
  state: string;
  created_at: string;
  updated_at: string;
}

export interface AppInfo {
  version: string;
  os: string;
  arch: string;
  machine: string;
  demo: boolean;
  preview?: boolean;
  kill_switch: boolean;
  schema_version: number;
  data_dir: string;
  collector: { running: boolean; addr: string | null; port: number; token_persisted: boolean; error: string | null };
  collector_health: Record<string, number> | null;
  gateway?: { running: boolean; port: number; error: string | null };
  gateway_stats?: Record<string, number> | null;
  updater_configured: boolean;
}

export interface CheckResult {
  status: string;
  detail_he: string;
  http_status: number | null;
  paid_call: boolean;
}

export interface Filter {
  provider?: string;
  machine?: string;
  project?: string;
  account_id?: string;
  model?: string;
  agent?: string;
  since?: string;
  until?: string;
  limit?: number;
  offset?: number;
  /** newest N requests of each conversation only */
  per_session?: number;
  /** only requests of these projects, by the conversation's project or its folder */
  project_ids?: number[];
}

export interface EnvComponent {
  name: string;
  detected: boolean;
  detail: string;
  support_he: string;
}

export interface AuditRow {
  id: number;
  at: string;
  actor: string;
  action: string;
  target: string;
  result: string;
  detail: string | null;
}

export interface BillingRow {
  provider: string;
  account_id: string | null;
  period_start: string;
  period_end: string;
  billed: string;
  currency: string;
  source: string;
  imported_at: string;
  estimated_from_requests: string;
  requests_without_cost: number;
}
