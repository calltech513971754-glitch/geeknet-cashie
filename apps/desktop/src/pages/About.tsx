// About: what the program is, which version runs here, and what it does with data.
import { Card } from "../components/common";
import type { AppInfo } from "../types";
import logoUrl from "../assets/geeknet-logo.png";

export function About({ info }: { info: AppInfo | null }) {
  return (
    <>
      <div className="page-head"><h2>אודות</h2></div>
      <Card title={null}>
        <div className="about-top">
          <span className="logo-plate"><img src={logoUrl} alt="GeekNet" /></span>
          <div>
            <h3 className="ltr" style={{ margin: 0 }}>GeekNet_Cashier</h3>
            <p style={{ margin: "4px 0 0" }}>מודד במקום אחד את השימוש, המכסות וההוצאה על כלי AI: <bdi>Claude</bdi>, <bdi>ChatGPT</bdi>, <bdi>Gemini</bdi> ו־<bdi>Grok</bdi>.</p>
          </div>
        </div>
        <dl className="kv">
          <dt>גרסה</dt><dd className="ltr">{info?.version ?? "לא ידוע"}</dd>
          <dt>מערכת</dt><dd className="ltr">{info ? `${info.os} / ${info.arch}` : "לא ידוע"}</dd>
          <dt>גרסת מבנה הנתונים</dt><dd className="ltr">{info?.schema_version ?? "לא ידוע"}</dd>
          <dt>תיקיית הנתונים</dt><dd className="ltr" style={{ wordBreak: "break-all" }}>{info?.data_dir ?? "לא ידוע"}</dd>
          <dt>נבנה על ידי</dt><dd className="ltr">GeekNet</dd>
        </dl>
      </Card>
      <Card title="המידע שלך">
        <ul className="plain-list">
          <li>השימוש, השיחות והלקוחות נשמרים רק במחשב הזה.</li>
          <li>רשימת המבצעים רק מורדת. שום פרט על המחשב או על המנויים לא נשלח.</li>
          <li>דיווח תקלה נשלח רק בלחיצה, ולפני כן אפשר לראות מה יש בו.</li>
          <li>מפתחות API נשמרים במאגר האישורים של <bdi>Windows</bdi>, ולא בקובץ.</li>
        </ul>
      </Card>
    </>
  );
}
