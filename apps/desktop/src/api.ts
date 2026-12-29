// Thin typed bridge to the Rust host. Outside the desktop app (plain browser preview used for
// screenshots and UI tests) a clearly-labelled demo backend answers instead.
import type { ClaudeAccount } from "./accounts";
import type { Account, AlertRow, AppInfo, AuditRow, BudgetStatus, Budget, CheckResult, EnvComponent, Filter, ManagedRun, RequestRow, Summary, BillingRow, PlanAccountUsage, PlanExtra } from "./types";
import { previewInvoke } from "./preview";
import type { LoopHit } from "./components/LoopGuard";

export const inTauri = typeof window !== "undefined" && "__TAURI_INTERNALS__" in window;

/** Last app errors, kept only in memory (no message content: command name + error text). Sent with a bug report
 *  only when the person leaves "attach technical details" on; the host scrubs them again before sending. */
const recent: string[] = [];
export function noteError(where: string, e: unknown) {
  const t = new Date().toISOString().slice(11, 19);
  recent.push(`${t} ${where}: ${String(e instanceof Error ? e.message : e).slice(0, 300)}`);
  if (recent.length > 20) recent.shift();
}
export const recentErrors = () => [...recent];
if (typeof window !== "undefined") {
  window.addEventListener("error", (e) => noteError("window", e.message));
  window.addEventListener("unhandledrejection", (e) => noteError("promise", e.reason));
}

export async function call<T>(cmd: string, args?: Record<string, unknown>): Promise<T> {
  try {
    if (inTauri) {
      const { invoke } = await import("@tauri-apps/api/core");
      return await invoke<T>(cmd, args);
    }
    return await previewInvoke<T>(cmd, args);
  } catch (e) {
    noteError(cmd, e);
    throw e;
  }
}

/** Fires every few minutes while a Fable conversation stays active (sent by the app's background loop). */
export async function onFableRemind(cb: () => void): Promise<() => void> {
  if (!inTauri) {
    window.addEventListener("fable-remind", cb);
    return () => window.removeEventListener("fable-remind", cb);
  }
  const { listen } = await import("@tauri-apps/api/event");
  return listen("fable-remind", cb);
}

export async function onDataChanged(cb: () => void): Promise<() => void> {
  if (!inTauri) return () => {};
  const { listen } = await import("@tauri-apps/api/event");
  const un1 = await listen("data-changed", cb);
  const un2 = await listen("managed-stopped", cb);
  return () => {
    un1();
    un2();
  };
}

export type BrowserExtStatus = {
  folder: string | null; files_present: boolean; installed: boolean; registered: string[]; extension_id: string;
  host: { last_contact_at?: string; last_message_at?: string; last_result?: string; last_host?: string; messages?: number } | null;
  profiles: { browser: string; profile: string; name: string | null; loaded: boolean; disabled: boolean; path: string | null }[];
};

export type SessionCtlState = "stop" | "pause" | "handed_off";
export type SessionControls = { gate_installed: boolean; sessions: { session_id: string; state: SessionCtlState; since: string }[] };
export type HandoffTarget = "claude" | "sonnet" | "opus" | "codex";
export type HandoffResult = { path: string; prompt: string; cwd: string | null; title: string | null; requests: number; files: number; launched: boolean; launch_error: string | null };
export type AgLocal = { state: "never" | "off" | "ok" | "no_quota" | "not_running" | "no_answer" | "error"; on?: boolean; at?: string; quotas?: number; detail?: string };
export type ToolStatus = { tool: "grok_build" | "claude_code" | "codex" | "gemini_cli" | "antigravity_cli" | "gemini_app" | "gateway" | "browser"; state: "counted" | "waiting" | "not_connected" | "unsupported"; observations: number; last_at: string | null };

/** Result of the Claude Code `/usage` check that brings the weekly percent per model. */
export type ClaudeUsageState = { state: "never" | "busy" | "ok" | "login_needed" | "not_found" | "no_report" | "charged" | "error"; at?: string; detail?: string; auto?: boolean; windows?: number; accounts?: ClaudeAccount[] };

export const api = {
  appInfo: () => call<AppInfo>("app_info"),
  setDemoMode: (demo: boolean) => call<void>("set_demo_mode", { demo }),
  summary: (since: string) => call<Summary>("summary", { since }),
  planUsage: () => call<PlanAccountUsage[]>("plan_usage"),
  setPlanExtra: (provider: string, accountId: string | null, extra: PlanExtra | null) => call<void>("set_plan_extra", { provider, accountId, extra }),
  notifyUser: (title: string, body: string) => call<void>("notify_user", { title, body }),
  antigravityLocalState: () => call<AgLocal>("antigravity_local_state"),
  setAntigravityLocal: (on: boolean) => call<AgLocal>("set_antigravity_local", { on }),
  antigravityLocalRefresh: () => call<AgLocal>("antigravity_local_refresh"),
  antigravityPlan: () => call<{ path: string; exists: boolean; cli_folder: boolean; changed: boolean; conflict: string | null; token_persisted: boolean }>("antigravity_plan"),
  antigravityApply: (force: boolean) => call<{ backup: string | null; changed: boolean }>("antigravity_apply", { force }),
  getSessionNames: () => call<boolean>("get_session_names_enabled"),
  setSessionNames: (on: boolean) => call<void>("set_session_names_enabled", { on }),
  listRequests: (filter: Filter) => call<RequestRow[]>("list_requests", { filter }),
  renameSession: (provider: string | null, sessionId: string, title: string | null) => call<void>("rename_session", { provider, sessionId, title }),
  linkConversation: (provider: string | null, from: string, into: string | null) => call<void>("link_conversation", { provider, from, into }),
  setProjectAlias: (folder: string, name: string | null) => call<void>("set_project_alias", { folder, name }),
  exportCsv: (filter: Filter) => call<string>("export_csv", { filter }),
  backupNow: () => call<string>("backup_now"),
  purge: (days: number) => call<number>("purge_older_than_days", { days }),
  auditLog: () => call<AuditRow[]>("audit_log"),
  listAccounts: () => call<Account[]>("list_accounts"),
  addAccount: (provider: string, kind: string, displayName: string) => call<Account>("add_account", { provider, kind, displayName }),
  setAccountKey: (id: string, key: string) => call<string>("set_account_key", { id, key }),
  testAccount: (id: string) => call<CheckResult>("test_account", { id }),
  importBilling: (id: string, days: number) => call<{ periods: number; source: string }>("import_billing", { id, days }),
  checkUpdate: () => call<{ configured: boolean; available?: boolean; version?: string; notes?: string | null }>("check_update"),
  installUpdate: () => call<string>("install_update"),
  billingOverview: (days: number) => call<BillingRow[]>("billing_overview", { days }),
  disconnectAccount: (id: string) => call<void>("disconnect_account", { id }),
  deleteAccount: (id: string) => call<void>("delete_account", { id }),
  budgetStatus: () => call<BudgetStatus[]>("list_budget_status"),
  addBudget: (budget: Budget) => call<number>("add_budget", { budget }),
  deleteBudget: (id: number) => call<void>("delete_budget", { id }),
  listAlerts: (includeAck: boolean) => call<AlertRow[]>("list_alerts", { includeAck }),
  ackAlert: (id: number) => call<void>("ack_alert", { id }),
  scanAnomalies: () => call<number>("scan_anomalies"),
  listRuns: () => call<ManagedRun[]>("list_runs"),
  launchManaged: (a: { label: string; program: string; args: string[]; provider?: string; project?: string; cwd?: string; viaGateway?: boolean; runtime?: "host" | "docker" | "wsl"; target?: string }) => call<string>("launch_managed", a),
  stopRun: (id: string, graceSecs?: number) => call<string>("stop_run", { id, graceSecs }),
  stopRunNow: (id: string) => call<string>("stop_run_now", { id }),
  loopCheck: (burnTokens: number) => call<LoopHit[]>("loop_check", { burnTokens }),
  loopDecision: (runId: string, decision: "continue" | "stop_now" | "auto_stop") => call<void>("loop_decision", { runId, decision }),
  focusMainWindow: () => call<void>("focus_main_window"),
  openMiniWindow: () => call<void>("open_mini_window"),
  autostartStatus: () => call<boolean>("autostart_status"),
  setAutostart: (on: boolean) => call<boolean>("set_autostart", { on }),
  stopAllManaged: () => call<number>("stop_all_managed"),
  sessionControls: () => call<SessionControls>("session_controls"),
  sessionControl: (sessionId: string, action: "stop" | "pause" | "close" | "resume") => call<void>("session_control", { sessionId, action }),
  sessionHandoff: (sessionId: string, launch: boolean, target: HandoffTarget = "claude") => call<HandoffResult>("session_handoff", { sessionId, launch, target }),
  setKillSwitch: (on: boolean) => call<number>("set_kill_switch", { on }),
  claudeTelemetryPlan: () => call<{ path: string; exists: boolean; statusline_conflict?: boolean; changed_keys: string[]; conflicts: { key: string; existing: string; wanted: string }[]; token_persisted: boolean }>("claude_telemetry_plan"),
  claudeTelemetryApply: (force: boolean) => call<{ backup: string | null; changed_keys: string[]; statusline_conflict?: boolean }>("claude_telemetry_apply", { force }),
  codexTelemetryPlan: () => call<{ path: string; exists: boolean; changed: boolean; conflict: string | null; token_persisted: boolean }>("codex_telemetry_plan"),
  geminiTelemetryPlan: () => call<{ path: string; exists: boolean; changed: boolean; conflict: string | null; token_persisted: boolean }>("gemini_telemetry_plan"),
  geminiTelemetryApply: (force: boolean) => call<{ backup: string | null; changed: boolean }>("gemini_telemetry_apply", { force }),
  claudeUsageState: () => call<ClaudeUsageState>("claude_usage_state"),
  claudeUsageRefresh: () => call<ClaudeUsageState>("claude_usage_refresh"),
  setClaudeUsageAuto: (on: boolean) => call<void>("set_claude_usage_auto", { on }),
  grokTelemetryPlan: () => call<{ path: string; exists: boolean; cli_present: boolean; desktop_present: boolean; changed: boolean; conflict: string | null; token_persisted: boolean }>("grok_telemetry_plan"),
  grokTelemetryApply: (force: boolean) => call<{ backup: string | null; changed: boolean }>("grok_telemetry_apply", { force }),
  toolStatus: () => call<ToolStatus[]>("tool_status"),
  browserExtensionStatus: () => call<BrowserExtStatus>("browser_extension_status"),
  browserExtensionSetup: () => call<{ folder: string; extension_id: string; registered: string[]; manifest: string }>("browser_extension_setup"),
  codexTelemetryApply: (force: boolean) => call<{ backup: string | null; changed: boolean }>("codex_telemetry_apply", { force }),
  probeEnvironment: () => call<EnvComponent[]>("probe_environment"),
};
