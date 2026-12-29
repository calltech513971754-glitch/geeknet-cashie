import { createContext, useContext } from "react";

export type Lang = "he" | "en" | "ar";

const he = {
  subtitle: "ניטור ושליטה בצריכת AI",
  demoPill: "הדמיה • נתוני דוגמה",
  previewPill: "תצוגת דפדפן • נתוני דוגמה",
  search: "חיפוש",
  all: "הכל",
  nav_overview: "קופה ראשית", nav_accounts: "חשבונות", nav_agents: "סוכנים", nav_computers: "מחשבים", nav_projects: "פרויקטים",
  nav_budgets: "תקציבים", nav_alerts: "התראות", nav_reports: "דוחות", nav_updates: "עדכונים", nav_support: "תמיכה", nav_about: "אודות", nav_settings: "הגדרות", nav_guide: "מדריך", nav_conversations: "שיחות", nav_clients: "לקוחות ופרויקטים", nav_charts: "גרפים והיסטוריה", nav_offers: "חדשות ומבצעים", offers_new: "מבצעים חדשים",
  kpi_cost: "עלות API היום", kpi_cost_note: "עלות משוערת", kpi_tokens: "טוקנים היום", kpi_tokens_note: "מכסת מנוי: נפרדת",
  kpi_agents: "סוכנים פעילים", kpi_alerts: "התראות",
  live_activity: "פעילות בזמן אמת", stop_managed: "עצור פעילות מנוהלת",
  col_provider: "ספק", col_model: "מודל", col_project: "פרויקט", col_machine: "מחשב", col_state: "מצב", col_action: "פעולה",
  stop: "עצור", stop_now: "עצור מייד", stop_now_hint: "עוצר מייד את כל עץ התהליכים של הסוכן, בלי המתנה", no_control: "אין שליטה", no_control_reason: "הפעילות נצפתה אך אינה מנוהלת על ידי המערכת",
  cost_by_provider: "עלות לפי ספק", monthly_budget: "תקציב חודשי", limit: "מתוך", used: "נוצל",
  connect_account: "חבר חשבון", not_connected: "לא מחובר", connected: "מחובר",
  unknown: "לא ידוע", estimated: "משוער", reported: "מדווח", partial: "חלקי", unsupported: "לא נתמך",
  model_auto_unknown: "אוטומטי — המודל בפועל לא ידוע",
  state_running: "פעיל", state_partial: "מידע חלקי", state_stop_requested: "התבקשה עצירה", state_cancelled_locally: "נעצר מקומית",
  state_cancellation_confirmed: "הספק אישר ביטול", state_completed: "הושלם", state_failed: "נכשל", state_unknown: "לא ידוע",
  empty_activity: "עדיין לא נאספה פעילות. חבר חשבון או הגדר את Claude Code כדי להתחיל.",
  no_data: "אין נתונים", details: "פרטי פעילות", close: "סגור",
  bottom_reports: "דוחות", bottom_agents: "סוכנים", bottom_home: "בית", bottom_accounts: "חשבונות", bottom_settings: "הגדרות",
  updates: "עדכונים",
} as const;

export type Key = keyof typeof he;
type Dict = Record<Key, string>;

const en: Dict = {
  subtitle: "AI usage monitoring and control", demoPill: "Demo • sample data", previewPill: "Browser preview • sample data", search: "Search", all: "All",
  nav_overview: "Main Cashier", nav_accounts: "Accounts", nav_agents: "Agents", nav_computers: "Computers", nav_projects: "Projects", nav_budgets: "Budgets",
  nav_alerts: "Alerts", nav_reports: "Reports", nav_updates: "Updates", nav_support: "Support", nav_about: "About", nav_settings: "Settings", nav_guide: "Guide", nav_conversations: "Conversations", nav_clients: "Clients & projects", nav_charts: "Charts & weekly history", nav_offers: "News & offers", offers_new: "new offers",
  kpi_cost: "API cost today", kpi_cost_note: "Estimated cost", kpi_tokens: "Tokens today", kpi_tokens_note: "Subscription quota: separate", kpi_agents: "Active agents", kpi_alerts: "Alerts",
  live_activity: "Live activity", stop_managed: "Stop managed activity",
  col_provider: "Provider", col_model: "Model", col_project: "Project", col_machine: "Computer", col_state: "State", col_action: "Action",
  stop: "Stop", stop_now: "Stop now", stop_now_hint: "Immediately terminates the agent's whole process tree, no waiting", no_control: "No control", no_control_reason: "Observed but not managed by this app",
  cost_by_provider: "Cost by provider", monthly_budget: "Monthly budget", limit: "of", used: "used",
  connect_account: "Connect account", not_connected: "Not connected", connected: "Connected",
  unknown: "Unknown", estimated: "Estimated", reported: "Reported", partial: "Partial", unsupported: "Unsupported",
  model_auto_unknown: "Auto — actual model unknown",
  state_running: "Running", state_partial: "Partial data", state_stop_requested: "Stop requested", state_cancelled_locally: "Stopped locally",
  state_cancellation_confirmed: "Cancel confirmed by provider", state_completed: "Completed", state_failed: "Failed", state_unknown: "Unknown",
  empty_activity: "No activity collected yet. Connect an account or set up Claude Code to start.",
  no_data: "No data", details: "Activity details", close: "Close",
  bottom_reports: "Reports", bottom_agents: "Agents", bottom_home: "Home", bottom_accounts: "Accounts", bottom_settings: "Settings", updates: "Updates",
};

// Arabic: structure and RTL are prepared; strings fall back to English until translated (the offers tab is translated).
const ar: Dict = { ...en, nav_offers: "أخبار وعروض", offers_new: "عروض جديدة", nav_updates: "التحديثات", nav_support: "الدعم", nav_about: "حول البرنامج" };
const dicts: Record<Lang, Dict> = { he, en, ar };

export const dirOf = (l: Lang) => (l === "en" ? "ltr" : "rtl");
export const LangCtx = createContext<Lang>("he");
export const tFor = (lang: Lang) => (k: Key): string => dicts[lang][k] ?? he[k];
export function useT() {
  return tFor(useContext(LangCtx));
}

export const providerName: Record<string, string> = { anthropic: "Claude", openai: "OpenAI", google: "Gemini", xai: "Grok" };
export const providerTab: Record<string, string> = { anthropic: "Claude", openai: "ChatGPT / OpenAI", google: "Gemini", xai: "Grok" };
