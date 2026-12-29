// Typed bridge for the business layer (subscriptions, conversations, clients, hours, rates, reports).
import { call } from "./api";
import type { LogoCuts, LogoPair, LogoPlacement } from "./logoMath";

export type Subscription = {
  id: string; provider: string; label: string; account_email: string | null; workspace: string | null; plan_kind: string | null; plan_source: string;
  connection_kind: string | null; monthly_price: string | null; price_currency: string | null; archived: boolean; created_at: string; updated_at: string;
};
export type PowerState = {
  subscription_id: string; power: "on" | "off"; changed_at: string | null; changed_by: string | null; reason: string | null;
  control: "active" | "blocked_new" | "stopping" | "stopped_local" | "stop_failed" | "partial" | "monitor_only" | "unknown";
  enforced_channels: string[]; monitor_only_channels: string[]; running_managed: number;
  last_results: { at: string; channel: string; target: string; outcome: string; detail: string | null }[];
};
export type SubUsage = { requests: number; tokens_known: number | null; requests_without_tokens: number; cost_known_usd: string | null; requests_without_cost: number; models_seen: string[]; last_activity_at: string | null };
export type SubItem = { subscription: Subscription; power: PowerState; usage_24h: SubUsage; usage_30d: SubUsage; links: { subscription_id: string; match_kind: string; match_value: string }[] };
export type PendingAccount = { provider: string | null; account_id: string | null; email: string | null; requests: number; last_at: string | null };

export type Conversation = {
  id: string; provider: string | null; source_session_id: string; tool: string | null; channel: string | null; title: string; title_source: "manual" | "source" | "first_message" | "fallback";
  manual_title: string | null; source_title: string | null; subscription_id: string | null; account_label: string | null; project_id: number | null; project_name: string | null;
  client_name: string | null; work_item_id: number | null; folder: string | null;
  /** not assigned by hand, but it worked in a folder that is mapped to this project */
  folder_project_id: number | null; folder_project_name: string | null; folder_client_name: string | null;
  /** projects it was added to by hand in their summary: [id, client · project] */
  added_to?: [number, string][];
  /** taken out by hand of the project shown here, which does not count it */
  taken_out?: boolean; requests: number; tokens_known: number | null; open_url: string | null; created_at: string; updated_at: string;
};

export type ConvSum = { requests: number; tokens: number | null; requests_without_tokens: number; api_usd: string | null; estimate_usd: string | null; requests_without_cost: number };
export type SumResult = { rows: { id: string; title: string; provider: string | null; sum: ConvSum }[]; total: ConvSum };
export type SavedSum = { id: string; name: string; conversations: string[] };

/** What the conversations list can be filtered by. A project id 0 = belongs to no project; an account "" = not known. */
export type ConvQuery = {
  q?: string; provider?: string | null; subscription_id?: string | null; project_id?: number | null; client_id?: number | null; limit?: number; offset?: number;
  project_ids?: number[]; tools?: string[]; accounts?: string[]; from?: string | null; to?: string | null;
};
export type ConvFilterOptions = { tools: { key: string; provider: string | null; tool: string | null; conversations: number }[]; accounts: { label: string | null; providers: string[]; conversations: number }[] };

export type ProjectScope = { project_ids: number[]; from: string | null; to: string | null };
export type CostRow = { key: string; label: string | null; provider: string | null; sum: ConvSum; api_ils: string | null; estimate_ils: string | null };
/** key "" = requests that came without a conversation. removed = taken out by hand: listed, in no total. */
export type ConversationCost = CostRow & { choice: "auto" | "added" | "removed"; tool: string | null; account: string | null; accounts: number; last_day: string | null };
export type ProjectCosts = { total: CostRow | null; by_tool: CostRow[]; by_account: CostRow[]; by_model: CostRow[]; by_month: CostRow[]; by_task: CostRow[]; by_conversation: ConversationCost[] };
export type ProjectRules = { include: string[]; exclude: string[] };
export type ProjectPart = "tool" | "account" | "model" | "month" | "task" | "conversation";
export type ProjectColumn = "requests" | "tokens" | "api_usd" | "estimate_usd" | "value_usd" | "api_ils" | "estimate_ils";
export type ProjectSort = "value" | "tokens" | "requests" | "name";
export type ProjectView = { parts: ProjectPart[]; columns: ProjectColumn[]; sort: ProjectSort };

export type Client = { id: number; name: string; kind: "client" | "internal"; contact: string | null; notes: string | null; has_logo: boolean; archived: boolean };
export type BizProject = { id: number; client_id: number; client_name: string; name: string; kind: "retainer" | "adhoc" | "internal"; archived: boolean; mappings: [string, string][] };
export type Progress = { items: number; completed: number; delivered: number; client_approved: number; blocked: number; percent: string | null; method: string };
export type Contract = { id: number; client_id: number; project_id: number | null; name: string; period_start: string; period_end: string | null; expiry_policy: string; alert_percent: number | null; overage_policy: string; hourly_rate: string | null; rate_currency: string | null; archived: boolean };
export type Balance = { contract_id: number; purchased_minutes: number; added_minutes: number; deducted_minutes: number; adjusted_minutes: number; overage_minutes: number; pending_minutes: number; balance_minutes: number; alert: boolean;
  /** whole percent of the bought hours; null = no hours were bought */
  left_percent?: number | null;
  /** null = enough is left, or the client no longer works on this bank */
  level?: "low" | "empty" | null };
export type BizOverview = { clients: Client[]; projects: BizProject[]; progress: Record<string, Progress>; contracts: Contract[]; balances: Record<string, Balance>; unmapped_folders: [string, number][] };

export type WorkItem = {
  id: number; code: string; project_id: number; kind: string; title: string; request_text: string | null; request_source: string | null; received_at: string | null;
  description: string | null; acceptance: string | null; outcome: string | null; owner: string | null; priority: string | null; planned_hours: string | null;
  budget_amount: string | null; budget_currency: string | null; planned_start: string | null; actual_start: string | null; due_date: string | null;
  completed_at: string | null; owner_approved_at: string | null; delivered_at: string | null; client_approved_at: string | null; status: string;
  blockers: string | null; blocker_owner: string | null; next_action: string | null; weight: string; artifact_ref: string | null; created_at: string; updated_at: string;
};
export type WorkRow = { item: WorkItem; minutes: { worked: number; deducted: number; overage: number; pending: number; /** overage that no billing decision covers yet */ undecided?: number }; decision: { decision: string; billed_minutes: number; waived_minutes: number; approver: string; reason: string | null } | null };
export type TimeEntry = { id: number; project_id: number; work_item_id: number | null; user_name: string; source: string; started_at: string | null; ended_at: string | null; minutes: number | null; work_date: string; description: string | null; state: string; approved_by: string | null; supersedes: number | null; deducted_minutes: number; overage_minutes: number; billable?: boolean };
export type FxRate = { rate_date: string; rate: string; source: "boi" | "manual"; fetched_at: string; note: string | null };
export type DayPoint = {
  day: string; requests: number; has_activity: boolean; partial: boolean; input_tokens: number | null; output_tokens: number | null; cache_read_tokens: number | null; cache_write_tokens: number | null;
  reasoning_tokens: number | null; requests_without_tokens: number; cost_usd: string | null; requests_without_cost: number; cost_ils: string | null; requests_without_rate: number;
  human_minutes_approved: number; human_minutes_pending: number; ai_cumulative_secs: number | null; ai_wall_secs: number | null; requests_without_duration: number;
};
export type Series = { tz: string; days: DayPoint[]; totals: DayPoint };
export type SeriesFilter = { from: string; to: string; provider?: string | null; subscription_id?: string | null; model?: string | null; client_id?: number | null; project_id?: number | null; work_item_id?: number | null; channel?: string | null };
export type Branding = { business_name: string; contact: string | null; address: string | null; business_id: string | null; color: string; header: string | null; footer: string | null; terms: string | null; language: string; currency_display: string };
export type ReportRequest = { client_id: number; project_id: number | null; period_start: string; period_end: string; ai_exposure: "none" | "summary" | "detailed"; show_internal_cost: boolean; include_client_logo: boolean; note: string | null;
  customer?: CustomerOptions; manual_total?: { amount: string; currency: "ILS" | "USD" | "EUR" } | null; /** only for this report; null = as remembered */ logos?: LogoPair | null; /** see logoCut.ts */ logo_cuts?: LogoCuts };
/** "full" is the internal report and "summary" the customer's version, in reports of format 2. */
export type ReportKind = "full" | "summary";
/** What the customer's version shows. Remembered. */
export type CustomerOptions = { hours_per_task: boolean; dates: boolean; outcome: boolean; amounts: boolean; bank_balance: boolean; terms: boolean };
export type CustomerCheck = { total: string | null; currency: string | null; by_hand: boolean; total_missing: ("undecided" | "no_rate" | "mixed_currency")[]; undecided_minutes: number; ai_words: string[] };
export type LogoInfo = { data_url: string; width: number; height: number; placement: LogoPlacement; saved: boolean; own: boolean };
export type ReportLogos = { business_name: string; business: LogoInfo | null; client: LogoInfo | null };
/** The document and what to look at before it is issued. hours null = the check did not work. */
export type ReportPreview = { html: string; customer: CustomerCheck; hours: HoursCheck | null };
export type ReportFile = { file: string | null; opened: boolean; approved: boolean };
export type ShareDraft = { customer: boolean; phone: string | null; email: string | null; subject: string; text: string };
export type Prepared = { copied: boolean; opened: boolean; reason: string | null };
export type ReportRow = { id: number; number: string; version: number; kind: "summary" | "full"; client_id: number; project_id: number | null; period_start: string; period_end: string; created_at: string; created_by: string; pdf_path: string | null; note: string | null; format?: number };
export type CheckEntry = { id: number; work_date: string; project: string; description: string | null; minutes: number | null; state: string };
/** The hours in a report against the hours approved today. missing / extra null = the report kept no list of its entries. */
export type HoursCheck = {
  state: "match" | "differ" | "unknown"; approved_minutes: number | null; report_minutes: number; difference_minutes: number | null;
  missing: CheckEntry[] | null; extra: CheckEntry[] | null; pending_minutes: number; newer_version: number | null;
};
export type BackupInfo = { file: string; kind: "manual" | "before_update" | "before_restore" | "other"; created_at: string | null; size_bytes: number };
export type BackupContents = { schema_version: number; requests: number | null; clients: number | null; time_entries: number | null; last_activity_at: string | null };
export type BackupCheck = { info: BackupInfo; backup: BackupContents; now: BackupContents | null };
export type RestoreResult = { ok: boolean; file: string; created_at: string | null; at: string; safety_backup: string | null; error: string | null };
export type GuardConfig = { mode: "enforce" | "monitor"; response_secs: number; stop_timeout_secs: number; sound: boolean; quiet_from: string | null; quiet_to: string | null; burn_tokens: number; continue_minutes: number };
export type GuardAlert = {
  id: number; run_id: string; subscription_id: string | null; reason: string; mode: string; created_at: string; deadline_at: string; state: string; decided_by: string | null; continue_until: string | null; outcome: string | null; seconds_left: number;
  evidence: {
    label?: string | null; tool?: string | null; provider?: string | null; subscription_label?: string | null; account_email?: string | null; conversation?: string | null; session_id?: string | null;
    client?: string | null; project?: string | null; work_item?: string | null; models?: string[]; duration_secs?: number | null; window_secs?: number; requests_in_window?: number;
    tokens_in_window?: number | null; requests_without_tokens?: number; cost_usd_in_window?: string | null; sources?: string[]; accuracy?: string;
    signals?: { rule: string; evidence_he: string; evidence_en: string }[]; thresholds?: Record<string, number>; expected_action?: string; sound?: boolean; quiet?: boolean;
  };
};

export type ConvTimer = {
  id: number; provider: string; session_id: string; tool: string | null; title: string | null; folder: string | null; started_at: string; last_activity_at: string;
  ended_at: string | null; state: "running" | "ended" | "recorded" | "dismissed"; end_reason: string | null; project_id: number | null; project_name: string | null;
  client_id: number | null; client_name: string | null; work_item_id: number | null; time_entry_id: number | null; seconds: number; open_link?: string | null;
  /** false = measured and recorded, never charged */
  billable?: boolean;
};
export type ConvTimers = { items: ConvTimer[]; enabled: boolean; popup: boolean; idle_min: number };

export type ClaudeAppProbe = { supported: boolean; windows: number; controls: number; label: string | null; in_front: boolean; error: string | null };

export const biz = {
  convTimers: () => call<ConvTimers>("conv_timers"),
  convTimerAction: (action: "assign" | "stop" | "dismiss" | "anonymous" | "billable" | "not_billable", id: number, projectId?: number | null, workItemId?: number | null) =>
    call<void>("conv_timer_action", { action, id, projectId: projectId ?? null, workItemId: workItemId ?? null }),
  setFableAlarm: (on: boolean, quiet: boolean) => call<void>("set_fable_alarm", { on, quiet }),
  playFableChime: () => call<void>("play_fable_chime"),
  /** Fable in the Claude app's own chat window (model picker of the window, read by the background loop). */
  claudeAppFable: () => call<{ id: string; label: string } | null>("claude_app_fable"),
  claudeAppFocus: () => call<boolean>("claude_app_focus"),
  claudeAppProbe: () => call<ClaudeAppProbe>("claude_app_probe"),
  setConvTimerSettings: (enabled: boolean, popup: boolean, idleMin: number) => call<void>("set_conv_timer_settings", { enabled, popup, idleMin }),
  openTimersWindow: () => call<void>("open_timers_window"),
  hideTimersWindow: () => call<void>("hide_timers_window"),
  openConvTimerLink: (id: number) => call<void>("open_conv_timer_link", { id }),
  /** Double-click on a conversation name: open its window (link built in Rust). */
  openConversation: (provider: string, sessionId: string | null, channel?: string | null) => call<boolean | string>("open_conversation", { provider, sessionId, channel: channel ?? null }),
  /** What to tell the user after openConversation: the conversation itself, or only the provider's app/site. */
  openedText: (exact: boolean | string) => (typeof exact === "string" ? exact : exact ? "השיחה נפתחת…" : "אין קישור רשמי לשיחה עצמה, אז נפתחה האפליקציה או האתר של הספק. בחר שם את השיחה."),
  subscriptions: () => call<{ items: SubItem[]; pending: PendingAccount[] }>("subscriptions_overview"),
  addSubscription: (sub: Partial<Subscription> & { provider: string; label: string }) => call<Subscription>("add_subscription", { sub: { id: "", plan_source: "user", archived: false, created_at: "", updated_at: "", account_email: null, workspace: null, plan_kind: null, connection_kind: null, monthly_price: null, price_currency: null, ...sub } }),
  updateSubscription: (sub: Subscription) => call<void>("update_subscription", { sub }),
  linkSubscription: (id: string, kind: string, value: string) => call<void>("link_subscription", { id, kind, value }),
  unlinkSubscription: (kind: string, value: string) => call<void>("unlink_subscription", { kind, value }),
  deleteSubscription: (id: string) => call<void>("delete_subscription", { id }),
  setPower: (id: string, on: boolean, reason?: string) => call<{ power: PowerState; results: { run: string; outcome: string; detail: string }[] }>("set_subscription_power", { id, on, reason: reason ?? null }),
  conversations: (query: ConvQuery) =>
    call<{ items: Conversation[]; total: number }>("list_conversations", { query }),
  conversationSum: (ids: string[]) => call<SumResult>("conversation_sum", { ids }),
  savedSums: () => call<SavedSum[]>("saved_sums"),
  saveSum: (id: string | null, name: string, conversations: string[]) => call<SavedSum>("save_sum", { id, name, conversations }),
  deleteSum: (id: string) => call<void>("delete_sum", { id }),
  renameConversation: (id: string, title: string | null) => call<void>("rename_conversation", { id, title }),
  assignConversation: (id: string, projectId: number | null, workItemId: number | null) => call<void>("assign_conversation", { id, projectId, workItemId }),
  assignConversations: (ids: string[], projectId: number | null) => call<number>("assign_conversations", { ids, projectId }),
  conversationFilters: () => call<ConvFilterOptions>("conversation_filters"),
  projectCosts: (scope: ProjectScope) => call<ProjectCosts>("project_costs", { scope }),
  projectRules: (projectId: number) => call<ProjectRules>("project_rules", { projectId }),
  saveProjectRules: (projectId: number, rules: ProjectRules) => call<ProjectRules>("save_project_rules", { projectId, rules }),
  /** Conversations into the sum of these projects, or out of it. Adding one from elsewhere needs exactly one project. */
  chooseProjectConversations: (projectIds: number[], ids: string[], on: boolean) => call<void>("choose_project_conversations", { projectIds, ids, on }),
  projectView: () => call<ProjectView>("project_view"),
  saveProjectView: (view: ProjectView) => call<void>("save_project_view", { view }),
  exportProjectCsv: (headers: string[], rows: string[][]) => call<string>("export_project_csv", { headers, rows }),
  openSafeUrl: (url: string) => call<void>("open_safe_url", { url }),
  getTitlesFromContent: () => call<boolean>("get_titles_from_content"),
  setTitlesFromContent: (on: boolean) => call<void>("set_titles_from_content", { on }),
  overview: (includeArchived = false) => call<BizOverview>("biz_overview", { includeArchived }),
  addClient: (name: string, kind: string, contact?: string, notes?: string) => call<number>("add_client", { name, kind, contact: contact || null, notes: notes || null }),
  updateClient: (client: Client) => call<void>("update_client", { client }),
  setClientLogo: (id: number, dataUrl: string | null) => call<void>("set_client_logo", { id, dataUrl }),
  addProject: (clientId: number, name: string, kind: string) => call<number>("add_biz_project", { clientId, name, kind }),
  updateProject: (id: number, name: string, kind: string, archived: boolean) => call<void>("update_biz_project", { id, name, kind, archived }),
  mapProject: (projectId: number, kind: string, value: string) => call<void>("map_project", { projectId, kind, value }),
  unmapProject: (kind: string, value: string) => call<void>("unmap_project", { kind, value }),
  workItems: (projectId: number | null, clientId: number | null) => call<WorkRow[]>("list_work_items", { projectId, clientId }),
  addWorkItem: (item: Partial<WorkItem> & { project_id: number; kind: string; title: string }) => call<number>("add_work_item", { item: blankItem(item) }),
  updateWorkItem: (item: WorkItem) => call<void>("update_work_item", { item }),
  transition: (id: number, to: string, note?: string, evidence?: string, at?: string) => call<WorkItem>("transition_work_item", { id, to, note: note || null, evidence: evidence || null, at: at || null }),
  ownerApprove: (id: number, note?: string) => call<void>("owner_approve_work_item", { id, note: note || null }),
  history: (id: number) => call<{ events: { at: string; actor: string; event: string; from_status: string | null; to_status: string | null; note: string | null; evidence: string | null }[]; decisions: unknown[] }>("work_item_history", { id }),
  addNote: (projectId: number, day: string, kind: string, text: string) => call<number>("add_project_note", { projectId, day, kind, text }),
  timeline: (projectId: number, from: string, to: string) => call<{ days: { day: string; events?: { code: string; title: string; event: string; from: string | null; to: string | null; actor: string; note: string | null }[]; notes?: { kind: string; text: string; actor: string }[]; usage?: DayPoint }[]; progress: Progress }>("project_timeline", { projectId, from, to }),
  timeEntries: (projectId: number | null, clientId: number | null, from?: string, to?: string) => call<TimeEntry[]>("list_time_entries", { projectId, clientId, from: from ?? null, to: to ?? null }),
  setTimeBillable: (id: number, billable: boolean) => call<void>("set_time_entry_billable", { id, billable }),
  /** Put time that has no task on a task of the same project, so its overage can be decided. */
  setTimeItem: (id: number, workItemId: number) => call<void>("set_time_entry_item", { id, workItemId }),
  timer: (action: "start" | "pause" | "resume" | "stop" | "void", a: { id?: number; projectId?: number; workItemId?: number | null; description?: string }) =>
    call<unknown>("timer_action", { action, id: a.id ?? null, projectId: a.projectId ?? null, workItemId: a.workItemId ?? null, description: a.description ?? null }),
  addManualTime: (projectId: number, workItemId: number | null, workDate: string, minutes: number, description?: string) => call<number>("add_manual_time", { projectId, workItemId, workDate, minutes, description: description || null }),
  approveTime: (id: number) => call<TimeEntry>("approve_time_entry", { id }),
  correctTime: (id: number, minutes: number, reason: string) => call<number>("correct_time_entry", { id, minutes, reason }),
  addContract: (contract: Partial<Contract> & { client_id: number; name: string; period_start: string }, purchasedMinutes: number) =>
    call<number>("add_contract", { contract: { id: 0, project_id: null, period_end: null, expiry_policy: "none", alert_percent: 80, overage_policy: "track", hourly_rate: null, rate_currency: null, archived: false, ...contract }, purchasedMinutes }),
  updateContractRate: (id: number, rate: string | null, currency: string | null) => call<void>("update_contract_rate", { id, rate, currency }),
  bankEntry: (contractId: number, kind: string, minutes: number, note: string) => call<number>("bank_entry", { contractId, kind, minutes, note }),
  ledger: (contractId: number) => call<{ ledger: { id: number; kind: string; minutes: number; time_entry_id: number | null; at: string; actor: string; note: string | null }[]; balance: Balance }>("bank_ledger", { contractId }),
  decideBilling: (workItemId: number, decision: string, billedMinutes: number, waivedMinutes: number, bankEffect: string, reason?: string) =>
    call<number>("decide_billing", { workItemId, decision, billedMinutes, waivedMinutes, bankEffect, reason: reason || null }),
  fxStatus: () => call<{ latest: FxRate | null; today: FxRate | null; recent: FxRate[]; last_fetch: string | null; last_error: string | null; source_url: string }>("fx_status"),
  fxRefresh: () => call<number>("fx_refresh"),
  fxSetManual: (date: string, rate: string, note: string) => call<void>("fx_set_manual", { date, rate, note }),
  series: (filter: SeriesFilter) => call<Series>("daily_series", { filter }),
  getReportTz: () => call<string>("get_report_tz"),
  setReportTz: (tz: string) => call<void>("set_report_tz", { tz }),
  getBranding: () => call<{ branding: Branding; logo: string | null }>("get_branding"),
  setBranding: (branding: Branding) => call<void>("set_branding", { branding }),
  setBrandLogo: (dataUrl: string | null) => call<void>("set_brand_logo", { dataUrl }),
  previewReport: (request: ReportRequest, kind: "summary" | "full") => call<ReportPreview>("preview_report", { request, kind }),
  issueReport: (request: ReportRequest, correctNumber?: string) => call<{ number: string; version: number }>("issue_report", { request, correctNumber: correctNumber ?? null }),
  /** Before a report goes out: an issued report by its id, or the report that would be issued now. */
  checkReportHours: (what: { id: number } | { request: ReportRequest }) => call<HoursCheck>("check_report_hours", { id: "id" in what ? what.id : null, request: "request" in what ? what.request : null }),
  /** The same report with today's hours: a new version of its number. */
  reissueReport: (id: number, cuts: LogoCuts | null) => call<{ number: string; version: number }>("reissue_report", { id, cuts }),
  reports: (clientId: number | null) => call<ReportRow[]>("list_reports", { clientId }),
  reportHtml: (id: number) => call<string>("report_html", { id }),
  exportReportPdf: (id: number) => call<string>("export_report_pdf", { id }),
  reportLogos: (clientId: number) => call<ReportLogos>("report_logos", { clientId }),
  saveLogoPlaces: (clientId: number, places: LogoPair) => call<void>("save_logo_places", { clientId, places }),
  customerOptions: () => call<CustomerOptions>("get_customer_options"),
  setCustomerOptions: (options: CustomerOptions) => call<void>("set_customer_options", { options }),
  reportFile: (id: number) => call<ReportFile>("report_file_state", { id }),
  openReportPdf: (id: number) => call<ReportFile>("open_report_pdf", { id }),
  approveReportPdf: (id: number) => call<ReportFile>("approve_report_pdf", { id }),
  shareDraft: (id: number) => call<ShareDraft>("report_share_draft", { id }),
  /** Opens a chat or a mail draft with the approved file. The app itself sends nothing. */
  shareReport: (a: { id: number; channel: "whatsapp" | "mail"; to: string; subject: string; text: string; internalOk: boolean }) => call<Prepared>("share_report", a),
  openReportsFolder: () => call<void>("open_reports_folder"),
  backups: () => call<BackupInfo[]>("list_backups"),
  checkBackup: (file: string) => call<BackupCheck>("check_backup", { file }),
  /** Leaves the backup ready for the next start and restarts the app. */
  restoreBackup: (file: string) => call<void>("restore_backup", { file }),
  restoreResult: () => call<RestoreResult | null>("restore_result"),
  dismissRestoreResult: () => call<void>("dismiss_restore_result"),
  openBackupsFolder: () => call<void>("open_backups_folder"),
  guardAlerts: (activeOnly: boolean) => call<GuardAlert[]>("guard_alerts", { activeOnly }),
  guardDecide: (id: number, decision: "continue" | "stop_now" | "dismiss", continueMinutes?: number) => call<string>("guard_decide", { id, decision, continueMinutes: continueMinutes ?? null }),
  getGuardConfig: (scope?: string) => call<GuardConfig>("get_guard_config", { scope: scope ?? null }),
  setGuardConfig: (scope: string, config: GuardConfig | null) => call<void>("set_guard_config", { scope, config }),
};

function blankItem(p: Partial<WorkItem>): WorkItem {
  return {
    id: 0, code: "", kind: "development", title: "", request_text: null, request_source: null, received_at: null, description: null, acceptance: null, outcome: null, owner: null, priority: null,
    planned_hours: null, budget_amount: null, budget_currency: null, planned_start: null, actual_start: null, due_date: null, completed_at: null, owner_approved_at: null,
    delivered_at: null, client_approved_at: null, status: "new", blockers: null, blocker_owner: null, next_action: null, weight: "1", artifact_ref: null, created_at: "", updated_at: "",
    project_id: 0, ...p,
  };
}

export const hm = (m: number | null | undefined) => (m == null ? "—" : `${m < 0 ? "-" : ""}${Math.floor(Math.abs(m) / 60)}:${String(Math.abs(m) % 60).padStart(2, "0")}`);
/** Overage of a task that still waits for a billing decision. */
export const undecidedOf = (r: WorkRow) => r.minutes.undecided ?? Math.max(0, r.minutes.overage - (r.decision?.billed_minutes ?? 0) - (r.decision?.waived_minutes ?? 0));
/** Approved billable time that no hour bank covered: nothing was deducted and it is not overage. */
export const notCovered = (e: TimeEntry) => e.state === "approved" && e.billable !== false && (e.minutes ?? 0) > 0 && !e.deducted_minutes && !e.overage_minutes;
/** What an approval really did to the hour bank, from the entry the backend returned. */
export function approvedText(e: TimeEntry): string {
  if (e.billable === false) return "אושר בלי חיוב. לא ירד מהבנק.";
  if (e.deducted_minutes && e.overage_minutes) return `אושר. ירדו מהבנק ${hm(e.deducted_minutes)}, והשאר חריגה של ${hm(e.overage_minutes)}`;
  if (e.deducted_minutes) return "אושר וירד מהבנק";
  if (e.overage_minutes) return `אושר, אבל לא נשארו שעות בבנק. הכול נרשם כחריגה של ${hm(e.overage_minutes)}`;
  return notCovered(e) ? "אושר, אבל לא ירד מהבנק: אין בנק שעות שמכסה את התאריך הזה" : "אושר";
}
export const statusHe: Record<string, string> = {
  new: "חדש", planning: "בתכנון", ready: "מוכן לעבודה", in_progress: "בביצוע", in_review: "בבדיקה", blocked: "חסום", waiting_client: "ממתין ללקוח",
  waiting_owner: "ממתין לאישור בעל העסק", done: "הושלם", delivered: "נמסר ללקוח", client_approved: "אושר על ידי הלקוח", paused: "מושהה", cancelled: "בוטל", reopened: "נפתח מחדש", closed: "נסגר",
};
export const kindHe: Record<string, string> = { development: "פיתוח", change: "שינוי", addon: "תוסף", fix: "תיקון", maintenance: "תחזוקה", other: "אחר" };
export const decisionHe: Record<string, string> = { in_bank: "כלול בבנק", overage_billed: "חריגה לחיוב", overage_waived: "חריגה ללא חיוב", partial: "חיוב חלקי", pending: "ממתין להחלטה", not_billable: "לא לחיוב מסיבה אחרת" };
export const controlHe: Record<string, [string, string]> = {
  active: ["ok", "פעיל"], blocked_new: ["warn", "חסום לבקשות חדשות"], stopping: ["warn", "עצירה בתהליך"], stopped_local: ["muted", "נעצר מקומית"], stop_failed: ["bad", "עצירה נכשלה"],
  partial: ["warn", "שליטה חלקית"], monitor_only: ["muted", "ניטור בלבד"], unknown: ["muted", "חיבור לא מזוהה — מצב לא ידוע"],
};
export const channelHe: Record<string, string> = {
  managed_runs: "ריצות שהופעלו מהאפליקציה", gateway: "API דרך ה-gateway המקומי", claude_code_hooks: "Claude Code (hooks)", claude_web: "claude.ai באתר", claude_desktop: "אפליקציית Claude",
  ide_extensions: "תוספי VS Code / Visual Studio", chatgpt_web: "ChatGPT באתר", codex_cli: "Codex CLI", gemini_web: "Gemini באתר", gemini_cli: "Gemini CLI", grok_web: "Grok באתר", grok_desktop: "Grok Build",
};
/** 2026-12-05 → 05/12/2026 */
export const dmy = (d: string) => d.slice(0, 10).split("-").reverse().join("/");
/** Which document a stored report is. Reports from before there were two keep their old names. */
export const versionOf = (x: ReportRow): "internal" | "customer" | "old" => ((x.format ?? 0) < 2 ? "old" : x.kind === "full" ? "internal" : "customer");
export const versionHe = (x: ReportRow) => ({ internal: "פנימי", customer: "ללקוח", old: x.kind === "full" ? "מלא" : "סיכום" })[versionOf(x)];
export const todayLocal = () => new Date().toLocaleDateString("en-CA", { timeZone: "Asia/Jerusalem" });
export const daysAgo = (n: number) => new Date(Date.now() - n * 86400000).toLocaleDateString("en-CA", { timeZone: "Asia/Jerusalem" });
