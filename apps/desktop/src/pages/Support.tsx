// Support: report a fault straight from the app, and the numbers of the reports sent from this computer.
import { Bug, LifeBuoy } from "lucide-react";
import { useEffect, useState } from "react";
import { Card, Empty } from "../components/common";
import { sentReports, type SentReport } from "../components/BugReport";
import { stamp } from "../format";
import { useT } from "../i18n";

export function Support({ onReport, refreshKey }: { onReport: () => void; refreshKey: number }) {
  const t = useT();
  const [list, setList] = useState<SentReport[] | null>(null);
  const [failed, setFailed] = useState(false);
  useEffect(() => { sentReports().then((l) => { setList(l); setFailed(false); }).catch(() => setFailed(true)); }, [refreshKey]);
  return (
    <>
      <div className="page-head"><h2>{t("nav_support")}</h2></div>
      <Card title={<><LifeBuoy size={18} aria-hidden /> {t("bug_title")}</>}>
        <p className="read">{t("sup_intro")}</p>
        <button className="btn primary" onClick={onReport}><Bug size={16} aria-hidden /> {t("bug_title")}</button>
        <p className="hint">{t("sup_note")}</p>
      </Card>
      <Card title={t("sup_sent")}>
        {list?.length ? (
          <div className="table-wrap"><table data-testid="sent-reports">
            <thead><tr><th style={{ width: 190 }}>{t("sup_c_id")}</th><th>{t("sup_c_what")}</th><th style={{ width: 90 }}>{t("sup_c_pic")}</th><th style={{ width: 130 }}>{t("sup_c_when")}</th></tr></thead>
            <tbody>{list.map((r) => <tr key={r.id}><td><bdi className="ltr">{r.id}</bdi></td><td dir="auto">{r.what}</td><td>{r.has_image ? t("sup_pic_yes") : t("sup_pic_no")}</td><td className="muted">{stamp(r.at)}</td></tr>)}</tbody>
          </table></div>
        ) : <Empty>{failed ? t("sup_failed") : list ? t("sup_empty") : t("sup_loading")}</Empty>}
      </Card>
    </>
  );
}
