// Browser-preview answers for the business commands. Everything here is DEMO data (labelled in the UI).
import { previewProject, type ProjectDemo } from "./previewProject";
import type { BackupInfo, BizOverview, Conversation, ConvTimer, CustomerOptions, DayPoint, GuardConfig, ReportRow, SubItem, TimeEntry, WorkRow } from "./bizApi";
import { auto } from "./logoMath";

const now = Date.now();
const iso = (minsAgo: number) => new Date(now - minsAgo * 60000).toISOString();
const day = (n: number) => new Date(now - n * 86400000).toLocaleDateString("en-CA", { timeZone: "Asia/Jerusalem" });

const convTimers: ConvTimer[] = [
  { id: 2, provider: "anthropic", session_id: "demo-s2", tool: "Claude Code", title: "תיקון טופס יצירת קשר (הדגמה)", folder: "acme-site", started_at: iso(23), last_activity_at: iso(1), ended_at: null, state: "running", end_reason: null, project_id: null, project_name: null, client_id: null, client_name: null, work_item_id: null, time_entry_id: null, seconds: 23 * 60 },
  { id: 1, provider: "openai", session_id: "demo-s1", tool: "Codex", title: null, folder: "billing", started_at: iso(95), last_activity_at: iso(40), ended_at: iso(40), state: "ended", end_reason: "idle", project_id: null, project_name: null, client_id: null, client_name: null, work_item_id: null, time_entry_id: null, seconds: 55 * 60 },
];
const power = (id: string, on: boolean) => ({
  subscription_id: id, power: on ? "on" : "off", changed_at: on ? null : iso(20), changed_by: on ? null : "owner", reason: on ? null : "כיבוי ידני",
  control: on ? "active" : "blocked_new", enforced_channels: ["managed_runs", "gateway", "claude_code_hooks"], monitor_only_channels: ["claude_web", "claude_desktop", "ide_extensions"],
  running_managed: on ? 1 : 0, last_results: [],
}) as SubItem["power"];
const usage = (req: number, tok: number | null, cost: string | null) => ({ requests: req, tokens_known: tok, requests_without_tokens: tok == null ? req : 0, cost_known_usd: cost, requests_without_cost: cost ? 0 : req, models_seen: ["claude-sonnet-demo"], last_activity_at: iso(3) });
let subs: SubItem[] = [
  { subscription: { id: "sub-a", provider: "anthropic", label: "Claude עבודה (הדגמה)", account_email: "demo-a@example.com", workspace: null, plan_kind: "Max", plan_source: "user", connection_kind: null, monthly_price: null, price_currency: null, archived: false, created_at: iso(9000), updated_at: iso(10) },
    power: power("sub-a", true), usage_24h: usage(42, 912000, "5.20"), usage_30d: usage(800, 12000000, "88.10"), links: [{ subscription_id: "sub-a", match_kind: "email", match_value: "demo-a@example.com" }] },
  { subscription: { id: "sub-b", provider: "anthropic", label: "Claude אישי (הדגמה)", account_email: "demo-b@example.com", workspace: null, plan_kind: "Pro", plan_source: "user", connection_kind: null, monthly_price: null, price_currency: null, archived: false, created_at: iso(9000), updated_at: iso(10) },
    power: power("sub-b", false), usage_24h: usage(5, 40000, null), usage_30d: usage(90, 1200000, null), links: [{ subscription_id: "sub-b", match_kind: "email", match_value: "demo-b@example.com" }] },
  { subscription: { id: "sub-c", provider: "xai", label: "Grok חינמי (הדגמה)", account_email: null, workspace: null, plan_kind: "Free", plan_source: "user", connection_kind: null, monthly_price: null, price_currency: null, archived: false, created_at: iso(9000), updated_at: iso(10) },
    power: { ...power("sub-c", true), control: "monitor_only", enforced_channels: [], monitor_only_channels: ["grok_web", "grok_desktop"], running_managed: 0 }, usage_24h: usage(3, null, null), usage_30d: usage(20, null, null), links: [] },
];

const conv = (i: number, title: string, src: Conversation["title_source"], project: string | null, folder = "GeekNet One"): Conversation => ({
  id: `conv-${i}`, provider: i % 3 === 2 ? "openai" : "anthropic", source_session_id: `demo-session-${i}abcdef`, tool: i % 3 === 2 ? "codex" : "claude_code", channel: "cli", title, title_source: src,
  manual_title: src === "manual" ? title : null, source_title: src === "source" ? title : null, subscription_id: "sub-a", account_label: "demo-a@example.com", project_id: project ? 1 : null, project_name: project,
  client_name: project ? "לקוח הדגמה בע״מ" : null, work_item_id: null, folder, folder_project_id: null, folder_project_name: null, folder_client_name: null, requests: 10 + i * 3, tokens_known: i === 4 ? null : 20000 * i, open_url: null, created_at: iso(i * 300), updated_at: iso(i * 20),
});
const conversations: Conversation[] = [
  conv(1, "הדגמה: תיקון כפתור ייצוא", "source", "אתר תדמית"), conv(2, "מסך תשלום חדש", "manual", "אתר תדמית"), conv(3, "תסדר את בדיקות הקופה שנכשלות", "first_message", null, "site-demo"),
  conv(4, "Claude · GeekNet One · " + day(1) + " · #demo4a", "fallback", null), conv(5, "עדכון מסמך אפיון", "source", null),
];

let sums: { id: string; name: string; conversations: string[] }[] = [];

const overview: BizOverview = {
  clients: [{ id: 1, name: "לקוח הדגמה בע״מ", kind: "client", contact: "דנה (הדגמה)", notes: null, has_logo: false, archived: false }, { id: 2, name: "GeekNet (פנימי)", kind: "internal", contact: null, notes: null, has_logo: false, archived: false }],
  projects: [{ id: 1, client_id: 1, client_name: "לקוח הדגמה בע״מ", name: "אתר תדמית", kind: "retainer", archived: false, mappings: [["folder", "site-demo"]] }, { id: 2, client_id: 2, client_name: "GeekNet (פנימי)", name: "GeekNet_Cashier", kind: "internal", archived: false, mappings: [] }],
  progress: { 1: { items: 3, completed: 1, delivered: 1, client_approved: 0, blocked: 1, percent: "33.3", method: "ממוצע משוקלל של משימות שהושלמו" }, 2: { items: 0, completed: 0, delivered: 0, client_approved: 0, blocked: 0, percent: null, method: "אין משימות" } },
  contracts: [{ id: 1, client_id: 1, project_id: null, name: "בנק 10 שעות (הדגמה)", period_start: day(20), period_end: null, expiry_policy: "none", alert_percent: 80, overage_policy: "ask", hourly_rate: "250", rate_currency: "ILS", archived: false }],
  balances: { 1: { contract_id: 1, purchased_minutes: 600, added_minutes: 0, deducted_minutes: 600, adjusted_minutes: 0, overage_minutes: 180, pending_minutes: 45, balance_minutes: 0, alert: true, left_percent: 0, level: "empty" } },
  unmapped_folders: [["GeekNet One", 42], ["experiments", 5]],
};
const item = (id: number, title: string, status: string, worked: number, overage: number): WorkRow => ({
  item: { id, code: `W-000${id}`, project_id: 1, kind: "development", title, request_text: null, request_source: null, received_at: day(15), description: null, acceptance: null, outcome: null, owner: "owner", priority: null, planned_hours: "4", budget_amount: null, budget_currency: null, planned_start: null, actual_start: day(14), due_date: day(-3), completed_at: status === "done" || status === "delivered" ? iso(3000) : null, owner_approved_at: null, delivered_at: status === "delivered" ? iso(2000) : null, client_approved_at: null, status, blockers: status === "blocked" ? "ממתין לחומרים מהלקוח" : null, blocker_owner: null, next_action: null, weight: "1", artifact_ref: null, created_at: iso(20000), updated_at: iso(100) },
  minutes: { worked, deducted: worked - overage, overage, pending: 0 }, decision: null,
});
const items: WorkRow[] = [item(1, "דף בית חדש", "delivered", 480, 0), item(2, "טופס יצירת קשר", "in_progress", 300, 180), item(3, "חיבור לסליקה", "blocked", 0, 0)];
const entries: TimeEntry[] = [
  { id: 1, project_id: 1, work_item_id: 1, user_name: "owner", source: "manual", started_at: null, ended_at: null, minutes: 480, work_date: day(10), description: "עיצוב ובנייה", state: "approved", approved_by: "owner", supersedes: null, deducted_minutes: 480, overage_minutes: 0 },
  { id: 2, project_id: 1, work_item_id: 2, user_name: "owner", source: "timer", started_at: null, ended_at: null, minutes: 300, work_date: day(3), description: "טופס + בדיקות", state: "approved", approved_by: "owner", supersedes: null, deducted_minutes: 120, overage_minutes: 180 },
  { id: 3, project_id: 1, work_item_id: 2, user_name: "owner", source: "manual", started_at: null, ended_at: null, minutes: 45, work_date: day(0), description: "תיקונים", state: "draft", approved_by: null, supersedes: null, deducted_minutes: 0, overage_minutes: 0 },
];
const point = (n: number): DayPoint => {
  const quiet = n % 7 === 5;
  const tok = quiet ? null : 40000 + ((n * 7919) % 90000);
  return {
    day: day(n), requests: quiet ? 0 : 20 + (n % 9) * 4, has_activity: !quiet, partial: n % 6 === 1, input_tokens: tok, output_tokens: tok == null ? null : Math.round(tok / 8), cache_read_tokens: null, cache_write_tokens: null, reasoning_tokens: null,
    requests_without_tokens: n % 6 === 1 ? 3 : 0, cost_usd: tok == null ? null : (tok / 20000).toFixed(2), requests_without_cost: 0, cost_ils: tok == null || n === 0 ? null : (tok / 20000 * 3.7).toFixed(2), requests_without_rate: n === 0 ? 5 : 0,
    human_minutes_approved: n % 4 === 0 ? 120 : 0, human_minutes_pending: 0, ai_cumulative_secs: quiet ? null : 3600 + n * 60, ai_wall_secs: quiet ? null : 2400 + n * 30, requests_without_duration: 0,
  };
};
let guard: GuardConfig = { mode: "enforce", response_secs: 60, stop_timeout_secs: 10, sound: true, quiet_from: null, quiet_to: null, burn_tokens: 1_000_000, continue_minutes: 30 };
let fromContent = true;
const reports: ReportRow[] = [{ id: 1, number: "GN-2026-0001", version: 1, kind: "summary", client_id: 1, project_id: 1, period_start: day(30), period_end: day(1), created_at: iso(600), created_by: "owner", pdf_path: null, note: null, format: 2 }];
// a wide drawn shape instead of a real logo (the app itself takes only PNG and JPEG)
const shape = (text: string, w: number) => `data:image/svg+xml,${encodeURIComponent(`<svg xmlns="http://www.w3.org/2000/svg" width="${w}" height="100"><rect width="${w}" height="100" rx="16" fill="darkslateblue"/><text x="50%" y="64" font-size="42" font-family="Arial" fill="white" text-anchor="middle">${text}</text></svg>`)}`;
const demoLogos = { business_name: "GeekNet", business: { data_url: shape("LOGO", 400), width: 400, height: 100, placement: auto({ width: 400, height: 100 }), saved: false, own: false }, client: { data_url: shape("DEMO", 200), width: 200, height: 100, placement: auto({ width: 200, height: 100 }), saved: false, own: true } };
let customerOptions: CustomerOptions = { hours_per_task: true, dates: false, outcome: false, amounts: true, bank_balance: false, terms: true };
const demoHours = { state: "differ", approved_minutes: 780, report_minutes: 720, difference_minutes: -60, pending_minutes: 45, newer_version: null, extra: [],
  missing: [{ id: 9, work_date: day(2), project: "אתר תדמית", description: "תיקוני טופס (הדגמה)", minutes: 60, state: "approved" }] };
const reportFile = { file: "GN-2026-0001-v1.pdf", opened: false, approved: false };
const reportHtml = `<!doctype html><html dir="rtl" lang="he"><body style="font-family:Segoe UI,Arial;padding:24px"><h2>דוח הדגמה</h2><p>בתצוגת הדפדפן אין נתונים אמיתיים. באפליקציה הדוח נבנה מהנתונים שלך ונשמר כ־PDF.</p><p><strong>מסמך זה אינו חשבונית מס.</strong></p></body></html>`;

const backups: BackupInfo[] = [
  { file: "cashier-20261228T060000Z.sqlite", kind: "manual", created_at: "2026-12-28T06:00:00Z", size_bytes: 18_400_000 },
  { file: "cashier-pre-migration-v8-20261221T070000Z-0a1b2c3d.sqlite", kind: "before_update", created_at: "2026-12-21T07:00:00Z", size_bytes: 15_900_000 },
];

const projectDemo: ProjectDemo = { conversations, overview, items };
export const demoFolders = (ids: number[]) => overview.projects.filter((x) => ids.includes(x.id)).flatMap((x) => x.mappings.map((m) => m[1]));

export function previewBiz(cmd: string, args: Record<string, unknown>): { hit: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ hit: true, value: value ?? null });
  const p = previewProject(cmd, args, projectDemo);
  if (p.hit) return p;
  switch (cmd) {
    case "subscriptions_overview": return ok({ items: subs, pending: [{ provider: "anthropic", account_id: "demo-acc-c", email: "demo-c@example.com", requests: 7, last_at: iso(40) }] });
    case "set_subscription_power": {
      subs = subs.map((s) => (s.subscription.id === args.id ? { ...s, power: { ...s.power, ...power(String(args.id), Boolean(args.on)), monitor_only_channels: s.power.monitor_only_channels, enforced_channels: s.power.enforced_channels } } : s));
      return ok({ power: subs.find((s) => s.subscription.id === args.id)?.power, results: [] });
    }
    case "add_subscription": case "update_subscription": case "link_subscription": case "unlink_subscription":
      throw new Error("תצוגת דפדפן: שינויים זמינים רק באפליקציה");
    case "conversation_sum": {
      const rows = (args.ids as string[]).flatMap((id) => { const c = conversations.find((x) => x.id === id); return c ? [{ id, title: c.title, provider: c.provider, sum: { requests: c.requests, tokens: c.tokens_known, requests_without_tokens: c.tokens_known == null ? c.requests : 0, api_usd: c.provider === "openai" ? "1.25" : null, estimate_usd: c.tokens_known == null ? null : (c.tokens_known / 20000).toFixed(2), requests_without_cost: c.tokens_known == null ? c.requests : 0 } }] : []; });
      const add = (k: "api_usd" | "estimate_usd") => { const v = rows.map((r) => r.sum[k]).filter((x) => x != null); return v.length ? v.reduce((s, x) => s + Number(x), 0).toFixed(2) : null; };
      return ok({ rows, total: { requests: rows.reduce((s, r) => s + r.sum.requests, 0), tokens: rows.reduce((s, r) => s + (r.sum.tokens ?? 0), 0), requests_without_tokens: rows.reduce((s, r) => s + r.sum.requests_without_tokens, 0), api_usd: add("api_usd"), estimate_usd: add("estimate_usd"), requests_without_cost: rows.reduce((s, r) => s + r.sum.requests_without_cost, 0) } });
    }
    case "saved_sums": return ok([...sums]);
    case "save_sum": {
      const s = { id: (args.id as string | null) ?? `sum-${sums.length + 1}`, name: String(args.name), conversations: args.conversations as string[] };
      sums = [...sums.filter((x) => x.id !== s.id), s];
      return ok(s);
    }
    case "delete_sum": sums = sums.filter((x) => x.id !== args.id); return ok();
    case "get_titles_from_content": return ok(fromContent);
    case "set_titles_from_content": fromContent = Boolean(args.on); return ok();
    case "biz_overview": return ok(overview);
    case "list_work_items": return ok(items.filter((w) => args.projectId == null || w.item.project_id === args.projectId));
    case "work_item_history": return ok({ events: [{ at: iso(3000), actor: "owner", event: "status", from_status: "in_progress", to_status: "done", note: null, evidence: null }], decisions: [] });
    case "list_time_entries": return ok(entries);
    case "conv_timers": return ok({ items: convTimers, enabled: true, popup: true, idle_min: 15 });
    case "conv_timer_action": {
      const t = convTimers.find((x) => x.id === args.id);
      if (t && args.action === "assign") { const p = overview.projects.find((x) => x.id === args.projectId); Object.assign(t, { project_id: p?.id ?? null, project_name: p?.name ?? null, client_id: p?.client_id ?? null, client_name: p?.client_name ?? null }); if (t.state === "ended") t.state = "recorded"; }
      if (t && args.action === "stop") Object.assign(t, { state: t.project_id ? "recorded" : "ended", ended_at: new Date().toISOString(), seconds: Math.round((Date.now() - Date.parse(t.started_at)) / 1000) });
      if (t && args.action === "dismiss") t.state = "dismissed";
      if (t && args.action === "anonymous") { Object.assign(t, { end_reason: "anonymous", project_id: null, project_name: null, client_id: null, client_name: null }); if (t.state === "ended") t.state = "dismissed"; }
      return ok();
    }
    case "set_conv_timer_settings": case "set_fable_alarm": case "play_fable_chime": case "open_timers_window": case "hide_timers_window": case "open_conv_timer_link": return ok();
    case "open_conversation": return ok(true);
    case "bank_ledger": return ok({ ledger: [{ id: 1, kind: "purchase", minutes: 600, time_entry_id: null, at: iso(20000), actor: "owner", note: "רכישה (הדגמה)" }], balance: overview.balances[1] });
    case "project_timeline": return ok({ days: [{ day: day(3), events: [{ code: "W-0002", title: "טופס", event: "status", from: "ready", to: "in_progress", actor: "owner", note: null }], notes: [{ kind: "note", text: "הלקוח אישר עיצוב (הדגמה)", actor: "owner" }], usage: point(3) }, { day: day(1), usage: point(1) }], progress: overview.progress[1] });
    case "daily_series": {
      const days = Array.from({ length: 30 }, (_, i) => point(29 - i));
      return ok({ tz: "Asia/Jerusalem", days, totals: { ...point(2), day: "", requests: days.reduce((a, d) => a + d.requests, 0) } });
    }
    case "fx_status": return ok({ latest: { rate_date: day(1), rate: "3.7020", source: "boi", fetched_at: iso(60), note: null }, today: null, recent: [], last_fetch: iso(60), last_error: null, source_url: "https://edge.boi.org.il/" });
    case "get_report_tz": return ok("Asia/Jerusalem");
    case "get_branding": return ok({ branding: { business_name: "GeekNet", contact: null, address: null, business_id: null, color: "#7c4dff", header: null, footer: null, terms: null, language: "he", currency_display: "ILS" }, logo: null });
    case "list_reports": return ok(reports);
    case "report_html": return ok(reportHtml);
    case "preview_report": return ok({ html: reportHtml, hours: demoHours, customer: { total: "1250", currency: "ILS", by_hand: false, total_missing: [], undecided_minutes: 0, ai_words: [] } });
    case "report_logos": return ok(demoLogos);
    case "save_logo_places": return ok();
    case "get_customer_options": return ok(customerOptions);
    case "set_customer_options": customerOptions = args.options as CustomerOptions; return ok();
    case "export_report_pdf": Object.assign(reportFile, { opened: false, approved: false }); reports[0].pdf_path = reportFile.file; return ok(reportFile.file);
    case "report_file_state": return ok({ ...reportFile });
    case "open_report_pdf": reportFile.opened = true; return ok({ ...reportFile });
    case "approve_report_pdf": reportFile.approved = true; return ok({ ...reportFile });
    case "report_share_draft": return ok({ customer: true, phone: "050-0000000", email: null, subject: "סיכום עבודה (הדגמה)", text: "שלום,\nמצורף סיכום העבודה." });
    case "share_report": return ok({ copied: false, opened: false, reason: "זמין רק באפליקציית שולחן העבודה" });
    case "check_report_hours": return ok(demoHours);
    case "list_backups": return ok(backups);
    case "check_backup": return ok({ info: backups.find((b) => b.file === args.file) ?? backups[0], backup: { schema_version: 8, requests: 5100, clients: 2, time_entries: 31, last_activity_at: "2026-12-21T06:58:00Z" }, now: { schema_version: 9, requests: 6240, clients: 3, time_entries: 40, last_activity_at: iso(3) } });
    case "restore_backup": case "reissue_report": case "open_backups_folder": throw new Error("זמין רק באפליקציית שולחן העבודה");
    case "restore_result": case "dismiss_restore_result": return ok();
    case "guard_alerts": return ok([]);
    case "provider_diagnostics": {
      const web = (p: boolean, m: boolean) => ({ extension_installed: true, pages: p ? { total: 12, day: 3, last_at: iso(30) } : null, messages: m ? { total: 9, day: 2, last_at: iso(31) } : null });
      return ok({ collector_running: true, anthropic: { web: web(true, true), otel: { total: 120, day: 40, last_at: iso(2) } }, openai: { web: web(false, false), codex_files: null, otel: null },
        google: { web: web(true, false), cli_configured: false, otel: null }, xai: { web: web(false, false), desktop_present: true, desktop: { total: 2, day: 0, last_at: iso(3000) }, cli_configured: false, otel: null } });
    }
    case "get_guard_config": return ok(guard);
    case "set_guard_config": guard = (args.config as GuardConfig) ?? guard; return ok();
    default: return { hit: false };
  }
}
