// Browser-preview backend. Everything here is DEMO data and the UI labels it as such.
import { demoFolders, previewBiz } from "./previewBiz";
import { previewOffers } from "./previewOffers";
import type { Account, AppInfo, BudgetStatus, ManagedRun, PlanAccountUsage, RequestRow, Summary } from "./types";

const now = Date.now();
const iso = (minsAgo: number) => new Date(now - minsAgo * 60000).toISOString();

function row(i: number, provider: string, model: string | null, displayed: string | null, project: string, machine: string, channel: string, tokens: [number, number] | null, cost: string | null, agent: string): RequestRow {
  return {
    id: `demo-${i}`, provider, provider_request_id: `demo_req_${i}`, channel, machine, account_id: null, project, session_id: null, agent, parent_agent: agent.startsWith("run-") ? agent : null,
    model_requested: null, model_reported: model, model_displayed: displayed, status: "ok",
    usage: tokens ? { input_total: tokens[0], cache_read: null, cache_write: null, output_total: tokens[1], reasoning: null } : { input_total: null, cache_read: null, cache_write: null, output_total: null, reasoning: null },
    cost_amount: cost, cost_currency: cost ? "USD" : null, cost_state: cost ? "estimate" : "unknown", cost_source: cost ? "demo" : null,
    match_certainty: "exact", destination_host: null, first_seen_at: iso(i * 7), last_seen_at: iso(i * 7), observation_count: 1, demo: true,
  };
}

const requests: RequestRow[] = [
  { ...row(1, "anthropic", "claude-sonnet-demo", null, "GeekNet One", "WIN11", "cli", [53200, 2100], "5.20", "run-1"), session_id: "demo-sess-1", session_name: "הדגמה: תיקון כפתור ייצוא", account_label: "demo-a@example.com" },
  { ...row(7, "anthropic", "claude-sonnet-demo", null, "GeekNet One", "WIN11", "cli", [41000, 1800], "4.10", "run-1"), first_seen_at: iso(8), last_seen_at: iso(8), session_id: "demo-sess-1", session_name: "הדגמה: תיקון כפתור ייצוא", account_label: "demo-a@example.com" },
  { ...row(8, "anthropic", "claude-haiku-demo", null, "GeekNet One", "WIN11", "cli", [1200, 200], "0.10", "run-1"), first_seen_at: iso(9), last_seen_at: iso(9), session_id: "demo-sess-1", session_name: "הדגמה: תיקון כפתור ייצוא", account_label: "demo-a@example.com" },
  row(2, "openai", "gpt-demo", null, "Studio", "Ubuntu (WSL)", "api", [8000, 900], "3.60", "Studio API"),
  row(3, "google", null, "Auto", "מחקר", "Chrome", "browser", null, null, "Gemini web"),
  row(4, "xai", null, null, "שיווק", "Chrome", "browser", null, null, "Grok web"),
  row(5, "google", "gemini-demo", null, "Studio", "WIN11", "api", [4000, 1300], "2.40", "Studio API"),
  row(6, "xai", "grok-demo", null, "Studio", "WIN11", "api", [900, 520], "1.20", "Studio API"),
  row(9, "anthropic", "claude-haiku-demo", null, "Studio", "WIN11", "api", [4000, 1300], "2.40", "Studio API"),
];

const inMins = (m: number) => new Date(now + m * 60000).toISOString();
const plans: PlanAccountUsage[] = [
  { provider: "anthropic", account_id: "demo-account-a", account_label: "demo-a@example.com", organization_id: null, sessions: 2, last_session_name: "הדגמה: תיקון כפתור ייצוא", source: "demo", connected: true, plan: "max", tokens_month: 4200000, requests_month: 610, month: { requests: 610, tokens: 4200000, requests_without_tokens: 0, api_usd: null, estimate_usd: "96.40", requests_without_cost: 0 },
    windows: [
      { window: "five_hour", used_percentage: 34, remaining_percentage: 66, resets_at: inMins(125), reset_since_report: false, used_usd: null, limit_usd: null, observed_at: iso(1), tokens_in_window: 55300, requests_in_window: 12, requests_without_tokens: 0,
        by_model: [
          { model: "claude-opus-demo", tokens: 41200, requests: 7, requests_without_tokens: 0, share_percentage: 74.5 },
          { model: "claude-haiku-demo", tokens: 14100, requests: 5, requests_without_tokens: 0, share_percentage: 25.5 },
        ] },
      { window: "seven_day", used_percentage: 52, remaining_percentage: 48, resets_at: inMins(3 * 1440), reset_since_report: false, used_usd: null, limit_usd: null, observed_at: iso(1), tokens_in_window: 912000, requests_in_window: 240, requests_without_tokens: 3 },
      { window: "seven_day:Duet", used_percentage: 61.1, remaining_percentage: 38.9, resets_at: inMins(3 * 1440), reset_since_report: false, used_usd: "305.50", limit_usd: "500.00", observed_at: iso(6), tokens_in_window: null, requests_in_window: null, requests_without_tokens: null },
      { window: "one_day:Duet", used_percentage: 6.1, remaining_percentage: 93.9, resets_at: inMins(1380), reset_since_report: false, used_usd: "4.50", limit_usd: "75.00", observed_at: iso(6), tokens_in_window: null, requests_in_window: null, requests_without_tokens: null },
    ] },
  { provider: "anthropic", account_id: "demo-account-b", account_label: "demo-b@example.com", organization_id: null, sessions: 1, last_session_name: "הדגמה: עיצוב מסך הבית", source: "demo", connected: false, plan: "pro",
    windows: [
      { window: "five_hour", used_percentage: 71.5, remaining_percentage: 28.5, resets_at: inMins(70), reset_since_report: false, used_usd: null, limit_usd: null, observed_at: iso(3), tokens_in_window: 120400, requests_in_window: 30, requests_without_tokens: 0,
        by_model: [{ model: "claude-sonnet-demo", tokens: 120400, requests: 30, requests_without_tokens: 0, share_percentage: 100 }] },
      { window: "seven_day", used_percentage: 18, remaining_percentage: 82, resets_at: inMins(5 * 1440), reset_since_report: false, used_usd: null, limit_usd: null, observed_at: iso(3), tokens_in_window: 301000, requests_in_window: 80, requests_without_tokens: 0 },
    ] },
  { provider: "openai", account_id: "demo-account-c", account_label: "demo-c@example.com", organization_id: null, sessions: 1, last_session_name: "הדגמה: עדכון מסמך", source: "demo", connected: true, plan: "plus",
    resets: { available: 2, items: [{ id: "demo-credit-late", expires_at: inMins(20 * 1440) }, { id: "demo-credit-soon", expires_at: inMins(4 * 1440) }] }, tokens_month: 800000, requests_month: 90, month_tokens_maker: 2500000,
    month: { requests: 90, tokens: 800000, requests_without_tokens: 0, api_usd: "3.10", estimate_usd: "12.25", requests_without_cost: 4 },
    windows: [
      { window: "seven_day", used_percentage: 64, remaining_percentage: 36, resets_at: inMins(2 * 1440), reset_since_report: false, used_usd: null, limit_usd: null, observed_at: iso(4), tokens_in_window: 210000, requests_in_window: 25, requests_without_tokens: 0 },
    ] },
];
const sessionTitles: Record<string, string> = {};
const projectAliases: Record<string, string> = {};
const links: Record<string, string> = {};
let sessionNames = true;

let runs: ManagedRun[] = [
  { id: "run-1", label: "Claude Code — GeekNet One", provider: "anthropic", project: "GeekNet One", command: "claude", pid: 4242, state: "running", created_at: iso(30), updated_at: iso(1) },
];
let accounts: Account[] = [];
let killSwitch = false;
const sessionCtl: Record<string, string> = {};

const summary = (): Summary => ({
  since: iso(24 * 60), requests: requests.length, cost_known: "12.40", requests_without_cost: 2, tokens_known: 70920, requests_without_tokens: 2,
  active_runs: runs.filter((r) => r.state === "running").length, open_alerts: 2,
  by_provider: [
    { provider: "anthropic", requests: 1, cost_known: "5.20", requests_without_cost: 0, tokens_known: 55300, requests_without_tokens: 0 },
    { provider: "openai", requests: 1, cost_known: "3.60", requests_without_cost: 0, tokens_known: 8900, requests_without_tokens: 0 },
    { provider: "google", requests: 2, cost_known: "2.40", requests_without_cost: 1, tokens_known: 5300, requests_without_tokens: 1 },
    { provider: "xai", requests: 2, cost_known: "1.20", requests_without_cost: 1, tokens_known: 1420, requests_without_tokens: 1 },
  ],
});

const budgets: BudgetStatus[] = [
  { budget: { id: 1, name: "תקציב חודשי (הדגמה)", scope_kind: "all", scope_value: null, period: "month", limit_amount: "200", currency: "USD", thresholds: [50, 80, 100], hard_block: false }, spent_known: "124.00", reserved: "0", requests_without_cost: 2, percent: 62, crossed_thresholds: [50] },
];

export async function previewInvoke<T>(cmd: string, args: Record<string, unknown> = {}): Promise<T> {
  const b = previewBiz(cmd, args);
  if (b.hit) return b.value as T;
  const o = previewOffers(cmd, args);
  if (o.hit) return o.value as T;
  const r = ((): unknown => {
    switch (cmd) {
      case "app_info":
        return { version: "0.1.0", os: "browser", arch: "-", machine: "preview", demo: true, preview: true, kill_switch: killSwitch, schema_version: 1, data_dir: "-", collector: { running: false, addr: null, port: 47821, token_persisted: false, error: "תצוגת דפדפן: אין collector" }, collector_health: null, gateway: { running: false, port: 47822, error: "תצוגת דפדפן: אין gateway" }, gateway_stats: null, updater_configured: false } satisfies AppInfo;
      case "summary": return summary();
      case "plan_usage": return plans;
      case "codex_account_state":
      case "codex_account_refresh": return { state: "ok", auto: true };
      case "set_codex_account_auto": return null;
      case "codex_use_reset": return "reset";
      case "claude_usage_state":
      case "claude_usage_refresh": return { state: "never", auto: true, accounts: [
        { place: "claude", folder: null, usual: true, added: false, email: "demo-a@example.com", state: "ok" },
        { place: "claude:2", folder: "C:\\Users\\USER\\claude-accounts\\account-2", usual: false, added: true, email: "demo-b@example.com", state: "login_needed" },
      ] };
      case "lost_accounts": return [];
      case "lost_account_seen":
      case "remove_added_account": return null;
      case "connect_account": return { state: "ok", email: args.email ?? "demo-b@example.com" };
      case "set_claude_usage_auto": return null;
      case "set_plan_extra": return null;
      case "antigravity_local_state": return { state: "never", on: false };
      case "set_antigravity_local": return { state: args.on ? "not_running" : "off", on: Boolean(args.on) };
      case "antigravity_local_refresh": return { state: "not_running", on: true };
      case "notify_user": return null;
      case "bug_report_details": return `- גרסה: 0.1.0\n- מערכת: browser / -\n- Windows: לא ידוע\n- סכמת נתונים: 1\n- שגיאות אחרונות: ${(args.errors as string[] | undefined)?.length ?? 0}`;
      case "send_bug_report": return { id: "GC-20261229-DEMO22", at: new Date().toISOString(), what: String(args.what), has_image: Boolean(args.image) };
      case "sent_bug_reports": return [{ id: "GC-20261228-DEMO77", at: new Date(Date.now() - 86400_000).toISOString(), what: "דוגמה: הטבלה לא נטענה", has_image: true }];
      case "tool_status": return [
        { tool: "claude_code", state: "counted", observations: 12, last_at: new Date().toISOString() },
        { tool: "codex", state: "waiting", observations: 0, last_at: null },
        { tool: "gemini_cli", state: "not_connected", observations: 0, last_at: null },
        { tool: "antigravity_cli", state: "not_connected", observations: 0, last_at: null },
        { tool: "grok_build", state: "waiting", observations: 0, last_at: null },
        { tool: "gateway", state: "waiting", observations: 0, last_at: null },
        { tool: "browser", state: "not_connected", observations: 0, last_at: null },
      ];
      case "browser_extension_status": return {
        folder: "C:\\Users\\USER\\AppData\\Local\\GeekNet_Cashier\\browser-extension", files_present: true, installed: true, registered: ["Chrome", "Edge"], extension_id: "klaanbbibcmogjdbfmfkndipglofofjh",
        host: null,
        profiles: [{ browser: "Chrome", profile: "Default", name: "אישי", loaded: true, disabled: false, path: null }, { browser: "Chrome", profile: "Profile 1", name: "עבודה", loaded: false, disabled: false, path: null }],
      };
      case "get_session_names_enabled": return sessionNames;
      case "set_session_names_enabled": sessionNames = Boolean(args.on); return null;
      case "list_requests": {
        const f = (args.filter ?? {}) as { provider?: string; project_ids?: number[] };
        const folders = f.project_ids?.length ? demoFolders(f.project_ids) : null;
        return requests.filter((r) => (!f.provider || r.provider === f.provider) && (!folders || folders.includes(r.project ?? "")))
          .map((r) => { const k = r.session_id ?? `req:${r.id}`; return { ...r, session_name: sessionTitles[k] ?? r.session_name, project_label: (r.project && projectAliases[r.project]) ?? null, group_key: links[k] ?? k }; });
      }
      case "link_conversation": {
        const from = String(args.from), into = args.into == null ? null : String(args.into);
        if (into && into !== from) { const to = links[into] ?? into; links[from] = to; for (const k of Object.keys(links)) if (links[k] === from) links[k] = to; } else delete links[from];
        return null;
      }
      case "rename_session": {
        const t = String(args.title ?? "").trim();
        if (t) sessionTitles[String(args.sessionId)] = t; else delete sessionTitles[String(args.sessionId)];
        return null;
      }
      case "set_project_alias": {
        const n = String(args.name ?? "").trim();
        if (n) projectAliases[String(args.folder)] = n; else delete projectAliases[String(args.folder)];
        return null;
      }
      case "list_runs": return runs;
      case "stop_run":
        runs = runs.map((r) => (r.id === args.id ? { ...r, state: "cancelled_locally" } : r));
        return "graceful";
      case "stop_run_now":
        runs = runs.map((r) => (r.id === args.id ? { ...r, state: "cancelled_locally" } : r));
        return "stopped_now";
      case "loop_check": return [];
      case "loop_decision": return null;
      case "session_controls": return { gate_installed: true, sessions: Object.entries(sessionCtl).map(([session_id, state]) => ({ session_id, state, since: iso(0) })) };
      case "session_control":
        if (args.action === "resume") delete sessionCtl[String(args.sessionId)];
        else sessionCtl[String(args.sessionId)] = args.action === "close" ? "handed_off" : String(args.action);
        return null;
      case "session_handoff":
        sessionCtl[String(args.sessionId)] = "handed_off";
        return { path: "C:\\Users\\you\\AppData\\Roaming\\GeekNet_Cashier\\handoffs\\handoff-demo.md", prompt: "Read the hand-off note at C:\\...\\handoff-demo.md and continue that work from where it stopped.", cwd: null, title: null, requests: 3, files: 2, launched: false, launch_error: "תצוגת דפדפן: פתיחת חלון זמינה רק באפליקציה" };
      case "focus_main_window": return null;
      case "stop_all_managed": {
        const n = runs.filter((r) => r.state === "running").length;
        runs = runs.map((r) => (r.state === "running" ? { ...r, state: "cancelled_locally" } : r));
        return n;
      }
      case "set_kill_switch": killSwitch = Boolean(args.on); return 0;
      case "list_accounts": return accounts;
      case "add_account": {
        const a: Account = { id: String(Math.random()), provider: args.provider as Account["provider"], kind: args.kind as Account["kind"], display_name: String(args.displayName), status: "unverified", key_ref: null, key_fingerprint: null, last_check_at: null, last_check_detail: null };
        accounts = [...accounts, a];
        return a;
      }
      case "delete_account": accounts = accounts.filter((a) => a.id !== args.id); return null;
      case "test_account": return { status: "unverified", detail_he: "תצוגת דפדפן: בדיקות חיבור זמינות רק באפליקציה", http_status: null, paid_call: false };
      case "list_budget_status": return budgets;
      case "list_alerts":
        return [
          { id: 1, rule: "demo_repeat", severity: "warning", title: "צריכה חריגה לדוגמה", evidence: "בדוק בקשות חוזרות", window_secs: 300, threshold: ">= 4", certainty: "estimated", suggested_action: "נתון הדגמה", created_at: iso(5), acknowledged: false },
          { id: 2, rule: "demo_budget", severity: "info", title: "חצית 50% מהתקציב החודשי", evidence: "62% מתוך $200", window_secs: null, threshold: "50%", certainty: "estimated", suggested_action: "נתון הדגמה", created_at: iso(50), acknowledged: false },
        ];
      case "probe_environment": return [];
      case "codex_telemetry_plan": return { path: "~/.codex/config.toml", exists: true, changed: true, conflict: null, token_persisted: false };
      case "gemini_telemetry_plan": return { path: "~/.gemini/settings.json", exists: false, changed: true, conflict: null, token_persisted: false };
      case "grok_telemetry_plan": return { path: "~/.grok/config.toml", exists: false, cli_present: false, desktop_present: true, changed: true, conflict: null, token_persisted: false };
      case "claude_telemetry_plan": return { path: "~/.claude/settings.json", exists: true, changed_keys: ["CLAUDE_CODE_ENABLE_TELEMETRY"], conflicts: [], token_persisted: false };
      case "audit_log": return [];
      case "price_catalog": return [];
      case "billing_overview": return [];
      case "check_update": return { configured: false };
      default:
        throw new Error("זמין רק באפליקציית שולחן העבודה");
    }
  })();
  return r as T;
}
