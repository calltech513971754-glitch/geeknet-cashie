import { Bell, Layers, Search } from "lucide-react";
import { useCallback, useEffect, useRef, useState } from "react";
import { api, onDataChanged } from "./api";
import { ProviderGlyph } from "./components/common";
import { Dock } from "./components/Dock";
import { Rail } from "./components/Rail";
import { LoopGuard } from "./components/LoopGuard";
import { FablePopupOpener } from "./components/FableAlarm";
import { LostAccounts } from "./components/LostAccounts";
import { ResetAlerts } from "./components/ResetAlerts";
import { AutoUpdater } from "./components/AutoUpdater";
import { BugReportDialog } from "./components/BugReport";
import { OfferPopup } from "./components/OfferPopup";
import { useBars } from "./bars";
import { dirOf, firstLang, LangCtx, langs, providerTab, SetLangCtx, tFor, type Lang } from "./i18n";
import { footPages, railPages, screens, type Page } from "./screens";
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
import type { LookPart } from "./pages/SettingsLook";
import { Support } from "./pages/Support";
import { Updates } from "./pages/Updates";
import { useOffers } from "./offers";
import type { AppInfo } from "./types";
import logoUrl from "./assets/geeknet-logo.png";

const allPages: Page[] = [...railPages, ...footPages];
/** Pages of words and forms: not wider than 1240 px. */
const textPages: Page[] = ["settings", "support", "about", "updates"];

export default function App() {
  const [lang, setLang] = useState<Lang>(firstLang);
  const [page, setPage] = useState<Page>("home");
  const [provider, setProvider] = useState<string | null>(null);
  const [info, setInfo] = useState<AppInfo | null>(null);
  const [pendingUpdate, setPendingUpdate] = useState<string | null>(null);
  const [refreshKey, setRefreshKey] = useState(0);
  const [q, setQ] = useState("");
  const [noScreen, setNoScreen] = useState(false);
  const main = useRef<HTMLElement>(null);
  const { rail } = useBars();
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
  // F1 opens the guide from every screen
  useEffect(() => {
    const f1 = (e: KeyboardEvent) => { if (e.key === "F1") { e.preventDefault(); if (!document.querySelector("[aria-modal=true]")) setPage("guide"); } };
    window.addEventListener("keydown", f1);
    return () => window.removeEventListener("keydown", f1);
  }, []);

  const T = tFor(lang);
  const offers = useOffers();
  const newOffers = offers.state?.offers.filter((o) => o.pending).length ?? 0;
  // the part of "Look and accessibility" that a menu of a bar asked for
  const [look, setLook] = useState<{ part: LookPart } | null>(null);
  const go = (p: string) => { setLook(null); setPage(p as Page); main.current?.scrollTo?.({ top: 0 }); };
  const goHome = (p: Page) => { if (p === "home") setProvider(null); go(p); };
  const openLook = (part: LookPart) => { go("settings"); setLook({ part }); };
  const searchGo = () => {
    const w = q.trim().toLowerCase();
    if (!w) return;
    const hit = allPages.find((p) => T(screens[p].name).toLowerCase() === w) ?? allPages.find((p) => `${T(screens[p].name)} ${T(screens[p].short)}`.toLowerCase().includes(w));
    setNoScreen(!hit);
    if (hit) { setQ(""); goHome(hit); main.current?.focus(); }
  };

  return (
    <LangCtx.Provider value={lang}>
    <SetLangCtx.Provider value={setLang}>
      <a className="skip" href="#content" onClick={(e) => { e.preventDefault(); main.current?.focus(); }}>{T("skip")}</a>
      <div className={`shell ${rail.side === "end" ? "rail-end" : ""}`} dir={dirOf(lang)}>
        <Rail page={page} go={goHome} counts={{ offers: { n: newOffers, label: T("offers_new") } }} version={info?.version ?? null} waiting={pendingUpdate != null} onSettings={() => openLook("rail")} />

        <header className="topbar">
          <div className="title">
            <h1><bdi>GeekNet_Cashier</bdi>
              {info?.version && (
                <button className={`ver-chip ${pendingUpdate != null ? "pending" : ""}`} data-testid="ver-chip" onClick={() => go("updates")}
                  title={pendingUpdate != null ? T("version_waits", pendingUpdate) : T("version_is")}>
                  {pendingUpdate != null && <span className="ver-dot" role="img" aria-label={T("update_waits")} />}<bdi>{info.version}</bdi>
                </button>
              )}
            </h1>
            <p>{T("subtitle")}</p>
          </div>
          <div className="top-actions">
            {info?.demo && <span className="pill demo">{info.preview ? T("previewPill") : T("demoPill")}</span>}
            <AutoUpdater info={info} onPending={setPendingUpdate} />
            <div className="search" role="search">
              <Search size={16} aria-hidden />
              <input type="text" list="screen-names" aria-label={T("find_screen")} placeholder={T("find_screen")} value={q} aria-invalid={noScreen || undefined} aria-describedby={noScreen ? "no-screen" : undefined}
                onChange={(e) => { setQ(e.target.value); setNoScreen(false); }} onKeyDown={(e) => e.key === "Enter" && searchGo()} />
              <datalist id="screen-names">{allPages.map((p) => <option key={p} value={T(screens[p].name)} />)}</datalist>
              {noScreen && <span id="no-screen" className="search-none" role="status">{T("no_screen")}</span>}
            </div>
            <select className="lang" aria-label={T("language")} value={lang} onChange={(e) => setLang(e.target.value as Lang)}>
              {langs.map(([v, l]) => <option key={v} value={v} lang={v}>{l}</option>)}
            </select>
            <button className="icon-btn" aria-label={T("nav_alerts")} title={T("nav_alerts")} onClick={() => go("alerts")}><Bell size={18} aria-hidden /></button>
          </div>
          <span className="logo-plate"><img src={logoUrl} alt="GeekNet" /></span>
        </header>

        <main className={`main ${textPages.includes(page) ? "text-page" : ""}`} id="content" ref={main} tabIndex={-1} aria-label={T(screens[page].name)}>
          {(screens[page].hebrewOnly === "ar" ? lang === "ar" : lang !== "he" && screens[page].hebrewOnly) && <p className="hint" data-testid="he-only">{T("he_only")}</p>}
          {info?.demo && page !== "home" && <div className="banner demo">{T("demo_rows")}</div>}
          {(page === "home" || page === "accounts") && (
            <div className="card tabs" role="tablist" aria-label={T("providers")}>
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
          {page === "settings" && <Settings info={info} reload={reload} look={look} />}
          {page === "guide" && <Guide />}
        </main>

        {(!info?.demo || info.preview) && <OfferPopup offers={offers} />}
        {reporting && <BugReportDialog onClose={() => setReporting(false)} onSent={() => setReportsKey((k) => k + 1)} />}
        <LoopGuard />
        <ResetAlerts />
        {(!info?.demo || info.preview) && <LostAccounts />}
        <FablePopupOpener />
        <Dock page={page} go={goHome} area={main} onSettings={() => openLook("dock")} />
      </div>
    </SetLangCtx.Provider>
    </LangCtx.Provider>
  );
}
