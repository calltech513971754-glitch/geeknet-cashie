// The screens of the app: name, short name for the bars, icon.
import { BarChart3, Bell, BookOpen, Briefcase, Database, FolderKanban, Home, Info, LifeBuoy, LineChart, MessagesSquare, Monitor, PieChart, RefreshCw, Settings, Tag, Users, type LucideIcon } from "lucide-react";
import type { Key } from "./i18n";

/** Screens of the side bar that can move and hide, in their first order. */
export const railPages = ["home", "accounts", "conversations", "clients", "charts", "agents", "computers", "projects", "budgets", "alerts", "offers", "reports", "updates", "support", "about"] as const;
/** Always at the foot of the side bar. */
export const footPages = ["guide", "settings"] as const;
export type RailPage = (typeof railPages)[number];
export type Page = RailPage | (typeof footPages)[number];
/** Main screens on the movable bar; home stands in the middle. */
export const dockPages: Page[] = ["reports", "agents", "home", "accounts", "settings"];

export const screens: Record<Page, { name: Key; short: Key; icon: LucideIcon; /** The text inside is not translated yet: to neither language, or not to Arabic. */ hebrewOnly?: true | "ar" }> = {
  home: { name: "nav_overview", short: "bottom_home", icon: Home, hebrewOnly: true },
  accounts: { name: "nav_accounts", short: "nav_accounts", icon: Database, hebrewOnly: true },
  conversations: { name: "nav_conversations", short: "nav_conversations", icon: MessagesSquare, hebrewOnly: true },
  clients: { name: "nav_clients", short: "rail_clients", icon: Briefcase, hebrewOnly: true },
  charts: { name: "nav_charts", short: "rail_charts", icon: LineChart, hebrewOnly: true },
  agents: { name: "nav_agents", short: "nav_agents", icon: Users, hebrewOnly: true },
  computers: { name: "nav_computers", short: "nav_computers", icon: Monitor, hebrewOnly: true },
  projects: { name: "nav_projects", short: "nav_projects", icon: FolderKanban, hebrewOnly: true },
  budgets: { name: "nav_budgets", short: "nav_budgets", icon: PieChart, hebrewOnly: true },
  alerts: { name: "nav_alerts", short: "nav_alerts", icon: Bell, hebrewOnly: true },
  offers: { name: "nav_offers", short: "rail_offers", icon: Tag },
  reports: { name: "nav_reports", short: "nav_reports", icon: BarChart3, hebrewOnly: true },
  updates: { name: "nav_updates", short: "nav_updates", icon: RefreshCw },
  support: { name: "nav_support", short: "nav_support", icon: LifeBuoy },
  about: { name: "nav_about", short: "nav_about", icon: Info },
  guide: { name: "nav_guide", short: "nav_guide", icon: BookOpen, hebrewOnly: "ar" },
  settings: { name: "nav_settings", short: "nav_settings", icon: Settings },
};
