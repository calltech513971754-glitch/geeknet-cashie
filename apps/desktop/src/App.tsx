import { BarChart3, Info, LifeBuoy, Bell, Briefcase, LineChart, MessagesSquare, BookOpen, ChevronsLeft, ChevronsRight, Database, FolderGit2, FolderKanban, Home as HomeIcon, Layers, Monitor, PieChart, RefreshCw, Search, Settings as SettingsIcon, ShieldAlert, Tag, User, Users } from "lucide-react";
import { useCallback, useEffect, useState } from "react";
import { api, onDataChanged } from "./api";
import { ProviderGlyph } from "./components/common";
import { LoopGuard } from "./components/LoopGuard";
import { FablePopupOpener } from "./components/FableAlarm";
import { ResetAlerts } from "./components/ResetAlerts";
import { AutoUpdater } from "./components/AutoUpdater";
import { BugReportDialog } from "./components/BugReport";
import { OfferPopup } from "./components/OfferPopup";
import { dirOf, LangCtx, providerTab, tFor, type Key, type Lang } from "./i18n";
import { About } from "./pages/About";
import { Accounts } from "./pages/Accounts";
import { Agents } from "./pages/Agents";
import { Alerts } from "./pages/Alerts";
import { Budgets } from "./pages/Budgets";
import { Guide } from "./pages/Guide";
import { Charts } from "./pages/Charts";
import { Clients } from "./pages/Clients";
import { Conversations } from "./pages/Conversations";
import { Home } from "./pages/Home";
import { Offers } from "./pages/Offers";
import { Computers, Projects } from "./pages/Inventory";
import { Reports } from "./pages/Reports";
import { Settings } from "./pages/Settings";
import { Support } from "./pages/Support";
import { Updates } from "./pages/Updates";
import { useOffers } from "./offers";
import type { AppInfo } from "./types";
import logoUrl from "./assets/geeknet-logo.png";

type Page = "home" | "accounts" | "conversations" | "clients" | "charts" | "agents" | "computers" | "projects" | "budgets" | "alerts" | "offers" | "reports" | "updates" | "support" | "about" | "settings" | "guide";

const nav: [Page, Key, typeof HomeIcon][] = [
  ["home", "nav_overview", HomeIcon], ["accounts", "nav_accounts", Database], ["conversations", "nav_conversations", MessagesSquare], ["clients", "nav_clients", Briefcase],
  ["charts", "nav_charts", LineChart], ["agents", "nav_agents", Users], ["computers", "nav_computers", Monitor], ["projects", "nav_projects", FolderKanban], ["budgets", "nav_budgets", PieChart], ["alerts", "nav_alerts", ShieldAlert], ["offers", "nav_offers", Tag], ["reports", "nav_reports", BarChart3],
  ["updates", "nav_updates", RefreshCw], ["support", "nav_support", LifeBuoy], ["settings", "nav_settings", SettingsIcon], ["guide", "nav_guide", BookOpen], ["about", "nav_about", Info],
];

export default function App() {
  const [lang, setLang] = useState<Lang>(() => (localStorage.getItem("lang") as Lang) || "he");
  const [page, setPage] = useState<Page>("home");
  const [provider, setProvider] = useState<string | null>(null);
  const [collapsed, setCollapsed] = useState(false);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [pendingUpdate, setPendingUpdate] = useState<string | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [q, setQ] = useState("");
  const [reporting, setReporting] = useState(false);
  const [reportsKey, setReportsKey] = useState(0);

  const reload = useCallback(() => { api.appInfo().then(setInfo).catch(() => {}); setRefreshKey((k) => k + 1); }, []);
  useEffect(() => { reload(); }, [reload]);
  useEffect(() => {
    let un: (() => void) | undefined;
    let timer: number | undefined;
    onDataChanged(() => { window.clearTimeout(timer); timer = window.setTimeout(reload, 400); }).then((u) => (un = u));
    const iv = window.setInterval(reload, 30000);
    return () => { un?.(); window.clearInterval(iv); };
  }, [reload]);
  useEffect(() => { document.documentElement.dir = dirOf(lang); document.documentElement.lang = lang; localStorage.setItem("lang", lang); }, [lang]);

  const T = tFor(lang);
  const offers = useOffers();
  const newOffers = offers.state?.offers.filter((o) => o.pending).length ?? 0;
  const go = (p: string) => setPage(p as Page);
  const searchGo = () => {
    const hit = nav.find(([, k]) => T(k).toLowerCase().includes(q.trim().toLowerCase()));
    if (hit && q.trim()) setPage(hit[0]);
  };

  return (
    <LangCtx.Provider value={lang}>
      <div className={`shell ${collapsed ? "collapsed" : ""}`} dir={dirOf(lang)}>
        <header className="topbar">
          <div className="brand">
            <img className="brand-img" src={logoUrl} alt="GeekNet — Network of Things" />
          </div>
          <div className="title">
            <h1 className="ltr">GeekNet_Cashier
              {info?.version && (
                <button className={`ver-chip ${pendingUpdate != null ? "pending" : ""}`} data-testid="ver-chip" onClick={() => setPage("updates")}
                  title={pendingUpdate != null ? `עדכון לגרסה ${pendingUpdate} ממתין להתקנה. לחץ למסך העדכונים` : "הגרסה המותקנת"}>
                  {pendingUpdate != null && <span className="ver-dot" aria-label="עדכון ממתין" />}{info.version}
                </button>
              )}
            </h1>
            <p>{T("subtitle")}</p>
          </div>
          <div className="top-actions">
            <span className="pill demo" hidden={!info?.demo}>{info?.preview ? T("previewPill") : T("demoPill")}</span>
            <div className="search" role="search">
              <Search size={16} aria-hidden />
              <input aria-label={T("search")} placeholder={T("search")} value={q} onChange={(e) => setQ(e.target.value)} onKeyDown={(e) => e.key === "Enter" && searchGo()} />
            </div>
            <select className="lang" aria-label="Language" value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
              <option value="he">HE</option><option value="en">EN</option><option value="ar">AR</option>
            </select>
            <button className="icon-btn" aria-label={T("nav_alerts")} onClick={() => setPage("alerts")}><Bell size={19} /></button>
            <button className="icon-btn" aria-label={T("nav_settings")} onClick={() => setPage("settings")}><SettingsIcon size={19} /></button>
            <button className="icon-btn" aria-label={T("nav_accounts")} onClick={() => setPage("accounts")}><User size={19} /></button>
          </div>
        </header>

        <nav className="sidebar" aria-label="ניווט">
          <button className="collapse" onClick={() => setCollapsed(!collapsed)} aria-label={collapsed ? "הרחב תפריט" : "כווץ תפריט"} aria-expanded={!collapsed}>
            {(dirOf(lang) === "rtl") !== collapsed ? <ChevronsLeft size={18} /> : <ChevronsRight size={18} />}
          </button>
          {nav.map(([id, k, Icon]) => (
            <button key={id} className={`nav-item ${page === id ? "active" : ""}`} onClick={() => setPage(id)} aria-current={page === id ? "page" : undefined} title={T(k)}>
              <Icon size={20} aria-hidden /> <span>{T(k)}</span>
              {id === "offers" && newOffers > 0 && <b className="nav-count" aria-label={`${newOffers} ${T("offers_new")}`}>{newOffers}</b>}
            </button>
          ))}
        </nav>

        <main className="main">
          <AutoUpdater info={info} onPending={setPendingUpdate} />
          {info?.demo && page !== "home" && <div className="banner demo">{info.preview ? T("previewPill") : T("demoPill")} — הנתונים במסך זה אינם אמיתיים</div>}
          {(page === "home" || page === "accounts") && (
            <div className="card tabs" role="tablist" aria-label="ספקים">
              <button role="tab" aria-selected={provider == null} className={`tab ${provider == null ? "active" : ""}`} onClick={() => setProvider(null)}><Layers size={20} /> {T("all")}</button>
              {Object.keys(providerTab).map((p) => (
                <button key={p} role="tab" aria-selected={provider === p} className={`tab ${provider === p ? "active" : ""}`} onClick={() => setProvider(p)}>
                  <ProviderGlyph p={p} size={22} /> <span className="ltr">{providerTab[p]}</span>
                </button>
              ))}
            </div>
          )}
          {page === "home" && <Home provider={provider} refreshKey={refreshKey} go={go} />}
          {page === "accounts" && <Accounts provider={provider} />}
          {page === "conversations" && <Conversations />}
          {page === "clients" && <Clients />}
          {page === "charts" && <Charts />}
          {page === "agents" && <Agents refreshKey={refreshKey} />}
          {page === "computers" && <Computers />}
          {page === "projects" && <Projects />}
          {page === "budgets" && <Budgets />}
          {page === "alerts" && <Alerts refreshKey={refreshKey} />}
          {page === "offers" && <Offers offers={offers} />}
          {page === "reports" && <Reports />}
          {page === "updates" && <Updates info={info} />}
          {page === "support" && <Support onReport={() => setReporting(true)} refreshKey={reportsKey} />}
          {page === "about" && <About info={info} />}
          {page === "settings" && <Settings info={info} reload={reload} />}
          {page === "guide" && <Guide />}
        </main>

        {(!info?.demo || info.preview) && <OfferPopup offers={offers} />}
        {reporting && <BugReportDialog onClose={() => setReporting(false)} onSent={() => setReportsKey((k) => k + 1)} />}
        <LoopGuard />
        <ResetAlerts />
        <FablePopupOpener />
        <footer className="footer">
          <nav className="bottombar" aria-label="ניווט מהיר">
            <button onClick={() => setPage("reports")}><BarChart3 size={20} />{T("bottom_reports")}</button>
            <button onClick={() => setPage("agents")}><Users size={20} />{T("bottom_agents")}</button>
            <button className="home" onClick={() => { setPage("home"); setProvider(null); }} aria-label={T("bottom_home")}><HomeIcon size={24} /></button>
            <button onClick={() => setPage("accounts")}><Database size={20} />{T("bottom_accounts")}</button>
            <button onClick={() => setPage("settings")}><SettingsIcon size={20} />{T("bottom_settings")}</button>
          </nav>
          <div className="meta">
            <span className="ltr">{info ? (info.os === "windows" ? "Windows" : info.os) : ""}</span> •
            <button className="btn" style={{ padding: "2px 8px" }} onClick={() => setPage("updates")}>{T("updates")}</button> •
            <span className="row" style={{ gap: 4 }}><FolderGit2 size={15} /> GitHub</span>
          </div>
        </footer>
      </div>
    </LangCtx.Provider>
  );
}
