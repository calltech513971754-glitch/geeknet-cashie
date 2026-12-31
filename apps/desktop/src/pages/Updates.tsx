import { useState } from "react";
import { api } from "../api";
import { Card } from "../components/common";
import { useT } from "../i18n";
import whatsNew from "../../../../docs/WHATS_NEW.md?raw";
import type { AppInfo } from "../types";
import { autoUpdateOn, setAutoUpdate } from "../components/AutoUpdater";

export function Updates({ info }: { info: AppInfo | null }) {
  const t = useT();
  const [msg, setMsg] = useState<string | null>(null);
  const [avail, setAvail] = useState<string | null>(null);
  const [busy, setBusy] = useState(false);
  const [auto, setAuto] = useState(autoUpdateOn);
  const configured = info?.updater_configured ?? false;
  const check = async () => {
    setBusy(true); setMsg(null);
    try {
      const r = await api.checkUpdate();
      if (!r.configured) setMsg(t("up_not_configured"));
      else if (r.available) { setAvail(r.version ?? null); setMsg(`${t("up_available", r.version ?? "")}${r.notes ? "\n" + r.notes : ""}`); }
      else setMsg(t("up_latest"));
    } catch (e) { setMsg(String(e)); }
    setBusy(false);
  };
  const install = async () => {
    setBusy(true);
    try { setMsg(await api.installUpdate()); setAvail(null); } catch (e) { setMsg(String(e)); }
    setBusy(false);
  };
  return (
    <>
      <div className="page-head"><h2>{t("nav_updates")}</h2></div>
      <Card title={t("up_version")}>
        <dl className="kv">
          <dt>{t("up_installed")}</dt><dd className="ltr">{info?.version ?? t("unknown")}</dd>
          <dt>{t("up_from")}</dt><dd>{t("up_from_text")}</dd>
        </dl>
      </Card>
      <Card title={t("up_new")}>
        <ul className="plain-list" dir="rtl" lang="he">{whatsNew.split("\n").filter((l) => l.startsWith("•")).map((l) => <li key={l}>{l.slice(1).trim()}</li>)}</ul>
      </Card>
      <Card title={t("up_auto")}>
        <div className="row">
          <button className="btn" disabled={!configured || busy} title={!configured ? t("up_no_key") : undefined} onClick={check}>{t("up_check")}</button>
          {avail && <button className="btn primary" disabled={busy} onClick={install}>{t("up_install", avail)}</button>}
          {configured ? <span className="badge ok">{t("up_on")}</span> : <span className="badge bad">{t("up_off")}</span>}
        </div>
        <label className="row" style={{ gap: 8, marginTop: 8 }}>
          <input type="checkbox" checked={auto} onChange={(e) => { setAutoUpdate(e.target.checked); setAuto(e.target.checked); }} /> {t("up_auto_box")}
        </label>
        {msg && <div className="hint" role="status" style={{ fontWeight: 600, whiteSpace: "pre-line" }}>{msg}</div>}
        <p className="hint">{t(configured ? "up_how" : "up_how_off")} {t("up_smartscreen")}</p>
      </Card>
    </>
  );
}
