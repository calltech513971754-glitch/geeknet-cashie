import { Card, Certainty, useDialog } from "../components/common";
import { agentName, cleanName, money, niceModel, stamp } from "../format";
import { providerName, useT } from "../i18n";
import type { RequestRow } from "../types";
import { SessionControl } from "../components/SessionControl";

const n = (v: number | null) => (v == null ? "לא ידוע" : v.toLocaleString("en-US"));

export function RequestDetails({ r, onClose, onChange }: { r: RequestRow; onClose: () => void; onChange?: () => void }) {
  const t = useT();
  const box = useDialog(onClose);
  return (
    <div className="drawer-bg" onClick={onClose}>
      <div ref={box} role="dialog" aria-modal="true" aria-label={t("details")} onClick={(e) => e.stopPropagation()} className="drawer">
        <Card title={t("details")} extra={<button className="btn" onClick={onClose} autoFocus>{t("close")}</button>}>
          {r.demo && <div className="banner demo" style={{ marginBottom: 10 }}>נתון הדגמה</div>}
          <SessionControl r={r} onChange={onChange} />
          <dl className="kv">
            {cleanName(r.session_name) && <><dt>שיחה</dt><dd><bdi>{cleanName(r.session_name)}</bdi></dd></>}
            <dt>ספק</dt><dd>{providerName[r.provider ?? ""] ?? "לא ידוע"}</dd>
            <dt>ערוץ</dt><dd>{r.channel ?? "לא ידוע"}</dd>
            <dt>מודל שהתבקש</dt><dd className="ltr">{r.model_requested ?? "לא ידוע"}</dd>
            <dt>מודל שדווח בתשובה</dt><dd className="ltr">{r.model_reported ? (niceModel(r.model_reported) === r.model_reported ? r.model_reported : `${niceModel(r.model_reported)} (${r.model_reported})`) : "לא ידוע"}</dd>
            <dt>מודל מוצג בממשק</dt><dd className="ltr">{r.model_displayed ?? "לא ידוע"}</dd>
            <dt>מזהה בקשת ספק</dt><dd className="ltr">{r.provider_request_id ?? "לא ידוע"}</dd>
            <dt>מחשב / פרויקט</dt><dd>{r.machine ?? "לא ידוע"} / {r.project ?? "לא ידוע"}</dd>
            <dt>כלי</dt><dd><bdi>{agentName(r.agent) ?? "לא ידוע"}</bdi></dd>
            <dt>מזהה שיחה</dt><dd className="ltr">{r.session_id ?? "לא ידוע"}</dd>
            <dt>טוקני קלט (כולל cache)</dt><dd>{n(r.usage.input_total)}</dd>
            <dt>מתוכם cache read / write</dt><dd>{n(r.usage.cache_read)} / {n(r.usage.cache_write)}</dd>
            <dt>טוקני פלט (כולל reasoning)</dt><dd>{n(r.usage.output_total)}</dd>
            <dt>מתוכם reasoning</dt><dd>{n(r.usage.reasoning)}</dd>
            <dt>עלות</dt>
            <dd className="row">
              <span className="ltr">{r.cost_amount ? money(r.cost_amount, r.cost_currency ?? "USD") : "לא ידוע"}</span>
              <Certainty kind={r.cost_state === "reported_billing" ? "reported" : r.cost_state === "estimate" ? "estimated" : "unknown"} />
            </dd>
            <dt>מקור תמחור</dt><dd className="ltr">{r.cost_source ?? "—"}</dd>
            <dt>יעד רשת שנצפה</dt><dd className="ltr">{r.destination_host ?? "לא נצפה"}</dd>
            <dt>התאמת מקורות</dt><dd>{r.match_certainty === "exact" ? "לפי מזהה ספק" : "ללא מזהה — לא מוזג עם מקורות אחרים"} · {r.observation_count} תצפיות</dd>
            <dt>נראה לראשונה</dt><dd title={r.first_seen_at}>{stamp(r.first_seen_at)}</dd>
          </dl>
          <p className="hint">תוכן prompts ותשובות אינו נאסף. יעד רשת אינו הוכחה למיקום עיבוד הנתונים.</p>
        </Card>
      </div>
    </div>
  );
}
