// About: what the program is, which version runs here, and what it does with data.
import oflHeebo from "../assets/fonts/OFL-Heebo.txt?raw";
import oflArabic from "../assets/fonts/OFL-NotoSansArabic.txt?raw";
import { Card, More } from "../components/common";
import { useT } from "../i18n";
import type { AppInfo } from "../types";
import logoUrl from "../assets/geeknet-logo.png";

export function About({ info }: { info: AppInfo | null }) {
  const t = useT();
  const no = t("unknown");
  return (
    <>
      <div className="page-head"><h2>{t("nav_about")}</h2></div>
      <Card title={null}>
        <div className="about-top">
          <span className="logo-plate"><img src={logoUrl} alt="GeekNet" /></span>
          <div>
            <h3 className="ltr" style={{ margin: 0 }}>GeekNet_Cashier</h3>
            <p style={{ margin: "4px 0 0" }}>{t("ab_what")}</p>
          </div>
        </div>
        <dl className="kv">
          <dt>{t("up_version")}</dt><dd className="ltr">{info?.version ?? no}</dd>
          <dt>{t("ab_system")}</dt><dd className="ltr">{info ? `${info.os} / ${info.arch}` : no}</dd>
          <dt>{t("ab_schema")}</dt><dd className="ltr">{info?.schema_version ?? no}</dd>
          <dt>{t("ab_folder")}</dt><dd className="ltr" style={{ wordBreak: "break-all" }}>{info?.data_dir ?? no}</dd>
          <dt>{t("ab_by")}</dt><dd className="ltr">GeekNet</dd>
          <dt>{t("ab_fonts")}</dt><dd className="row"><bdi>Heebo, Noto Sans Arabic (SIL OFL 1.1)</bdi> <More title={t("ab_licence")} label={t("ab_licence")}><pre className="licence" tabIndex={0}>{oflHeebo}{"\n\n"}{oflArabic}</pre></More></dd>
        </dl>
      </Card>
      <Card title={t("ab_data")}>
        <ul className="plain-list">
          <li>{t("ab_d1")}</li>
          <li>{t("ab_d2")}</li>
          <li>{t("ab_d3")}</li>
          <li>{t("ab_d4")}</li>
        </ul>
      </Card>
    </>
  );
}
