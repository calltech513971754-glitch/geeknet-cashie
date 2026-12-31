// Daily charts: one measure per chart (no dual axes), days in Asia/Jerusalem by default.
// Unknown is not zero: a day with activity but no known value is drawn as an outlined "לא ידוע" bar.
import { useEffect, useMemo, useState } from "react";
import { biz, daysAgo, hm, todayLocal, type BizOverview, type DayPoint, type Series, type SubItem } from "../bizApi";
import { Card, Empty, Loading, Pager, SubTabs, usePaged, useSize } from "../components/common";
import { tokens } from "../format";
import { providerTab } from "../i18n";
import { weekLabel, weeklyPoints, weeksFrom } from "../weekly";

type Metric = "tokens" | "usd" | "ils" | "human" | "ai";
const metrics: [Metric, string][] = [["tokens", "טוקנים"], ["usd", "עלות API ($)"], ["ils", "עלות API (₪)"], ["human", "שעות אדם"], ["ai", "זמן AI"]];

export function value(d: DayPoint, m: Metric, wall: boolean): number | null {
  switch (m) {
    case "tokens": {
      // input already includes the cache tokens: adding them again would count them twice
      const parts = [d.input_tokens, d.output_tokens];
      return parts.every((x) => x == null) ? null : parts.reduce<number>((a, x) => a + (x ?? 0), 0);
    }
    case "usd": return d.cost_usd == null ? null : Number(d.cost_usd);
    case "ils": return d.cost_ils == null ? null : Number(d.cost_ils);
    case "human": return d.human_minutes_approved / 60;
    case "ai": { const s = wall ? d.ai_wall_secs : d.ai_cumulative_secs; return s == null ? null : s / 3600; }
  }
}
const fmt = (m: Metric, v: number | null) => v == null ? "לא ידוע" : m === "tokens" ? (v >= 1_000_000 ? tokens(v) : Math.round(v).toLocaleString("en-US")) : m === "usd" ? `$${v.toFixed(2)}` : m === "ils" ? `₪${v.toFixed(2)}` : hm(Math.round(v * 60));
const missing = (d: DayPoint, m: Metric) => m === "tokens" ? d.requests_without_tokens : m === "usd" ? d.requests_without_cost : m === "ils" ? d.requests_without_cost + d.requests_without_rate : m === "ai" ? d.requests_without_duration : 0;

type Period = "day" | "week";
const periods: [Period, string][] = [["day", "יומי"], ["week", "שבועי"]];
const RANGES: Record<Period, [string, string][]> = {
  day: [["7", "7 ימים"], ["30", "30 ימים"], ["90", "90 ימים"]],
  week: [["4", "4 שבועות"], ["12", "12 שבועות"], ["26", "26 שבועות"], ["52", "52 שבועות"]],
};

export function Charts() {
  const [metric, setMetric] = useState<Metric>("tokens");
  const [period, setPeriod] = useState<Period>("day");
  const [range, setRange] = useState("30");
  const [provider, setProvider] = useState("");
  const [sub, setSub] = useState("");
  const [project, setProject] = useState("");
  const [wall, setWall] = useState(false);
  const [asTable, setAsTable] = useState(false);
  const [data, setData] = useState<Series | null>(null);
  const [err, setErr] = useState<string | null>(null);
  const [subs, setSubs] = useState<SubItem[]>([]);
  const [ov, setOv] = useState<BizOverview | null>(null);
  useEffect(() => { biz.subscriptions().then((r) => setSubs(r.items)).catch(() => {}); biz.overview().then(setOv).catch(() => {}); }, []);
  useEffect(() => {
    const proj = ov?.projects.find((p) => String(p.id) === project);
    const from = period === "week" ? weeksFrom(todayLocal(), Number(range)) : daysAgo(Number(range) - 1);
    biz.series({ from, to: todayLocal(), provider: provider || null, subscription_id: sub || null, project_id: proj ? proj.id : null })
      .then((s) => { setData(s); setErr(null); }).catch((e) => setErr(String(e)));
  }, [period, range, provider, sub, project, ov]);

  const weekly = period === "week";
  const days = useMemo(() => (weekly ? weeklyPoints(data?.days ?? []) : data?.days ?? []), [data, weekly]);
  const pickPeriod = (p: Period) => { setPeriod(p); setRange(p === "week" ? "12" : "30"); };
  const total = data ? value(data.totals, metric, wall) : null;
  const totalMissing = data ? missing(data.totals, metric) : 0;
  return (
    <div className="page">
      <div className="page-head"><h2>{weekly ? "היסטוריה שבועית" : "גרפים יומיים"}</h2><SubTabs label="תקופה" tabs={periods} value={period} onChange={pickPeriod} /><SubTabs label="מדד" tabs={metrics} value={metric} onChange={setMetric} /></div>
      <div className="card mini-form" role="group" aria-label="סינון">
        <select aria-label="טווח" value={range} onChange={(e) => setRange(e.target.value)}>{RANGES[period].map(([v, l]) => <option key={v} value={v}>{l}</option>)}</select>
        <select aria-label="ספק" value={provider} onChange={(e) => setProvider(e.target.value)}><option value="">כל הספקים</option>{Object.keys(providerTab).map((p) => <option key={p} value={p}>{providerTab[p]}</option>)}</select>
        <select aria-label="מנוי" value={sub} onChange={(e) => setSub(e.target.value)}><option value="">כל המנויים</option>{subs.map((s) => <option key={s.subscription.id} value={s.subscription.id}>{s.subscription.label}</option>)}</select>
        <select aria-label="פרויקט" value={project} onChange={(e) => setProject(e.target.value)}><option value="">כל הפרויקטים</option>{ov?.projects.map((p) => <option key={p.id} value={p.id}>{p.client_name} · {p.name}</option>)}</select>
        {metric === "ai" && <label className="row" style={{ gap: 4 }}><input type="checkbox" checked={wall} onChange={(e) => setWall(e.target.checked)} /> זמן שעון (בלי כפילות בין סוכנים במקביל)</label>}
        <label className="row" style={{ gap: 4 }}><input type="checkbox" checked={asTable} onChange={(e) => setAsTable(e.target.checked)} /> הצג כטבלה</label>
        <span className="hint" style={{ margin: 0 }}>אזור זמן: <bdi className="ltr">{data?.tz ?? "Asia/Jerusalem"}</bdi></span>
      </div>
      {err && <div className="banner">{err}</div>}
      <Card className="fit-card grow" extra={!asTable && <div className="legend"><span><i style={{ background: "var(--primary-2)" }} />{weekly ? "שבוע" : "יום"} עם נתון חלקי</span><span><i style={{ border: "1px dashed var(--muted)" }} />פעילות בלי נתון (לא ידוע)</span></div>} title={<>{metrics.find(([k]) => k === metric)![1]} <small>סה״כ בתקופה: <bdi>{data ? fmt(metric, total) : "…"}</bdi>{totalMissing ? <> · ועוד <bdi>{totalMissing}</bdi> בקשות שאין להן נתון</> : ""}</small></>}>
        {!data && !err ? <Loading /> : days.every((d) => !d.has_activity && d.human_minutes_approved === 0) ? <Empty>אין פעילות בתקופה ובסינון שנבחרו.</Empty>
          : asTable ? <DayTable days={days} metric={metric} wall={wall} weekly={weekly} /> : <BarChart days={days} metric={metric} wall={wall} weekly={weekly} />}
        {weekly && <p className="hint" style={{ margin: 0 }}>שבוע מתחיל ביום ראשון. השבוע הנוכחי כולל רק את הימים שעברו עד עכשיו.</p>}
        {metric === "ils" && <p className="hint" style={{ margin: 0 }}>כל יום מומר בשער היציג של בנק ישראל לאותו יום (או השער האחרון שפורסם לפניו). יום בלי שער מוצג "לא ידוע".</p>}
        {metric === "ai" && <p className="hint" style={{ margin: 0 }}>זמן AI אינו שעות עבודה ואינו יורד מבנק השעות. מצטבר = סכום זמני כל הסוכנים; זמן שעון = כמה זמן לפחות סוכן אחד עבד.</p>}
      </Card>
    </div>
  );
}

/** "2026-12-19" → "19.12" */
const dayLabel = (d: string) => `${Number(d.slice(8, 10))}.${Number(d.slice(5, 7))}`;

function BarChart({ days, metric, wall, weekly }: { days: DayPoint[]; metric: Metric; wall: boolean; weekly: boolean }) {
  const lab = (d: string) => (weekly ? weekLabel(d) : dayLabel(d));
  const [ref, size] = useSize<HTMLDivElement>();
  const [hover, setHover] = useState<number | null>(null);
  const w = size?.w ?? 800, h = Math.max(120, (size?.h ?? 300) - 8);
  const vals = useMemo(() => days.map((d) => value(d, metric, wall)), [days, metric, wall]);
  const max = Math.max(1e-9, ...vals.map((v) => v ?? 0));
  const padB = 22, padT = 18, padX = 8;
  const bw = (w - padX * 2) / Math.max(1, days.length);
  const barW = Math.max(2, Math.min(36, bw - 2));
  const y = (v: number) => padT + (h - padT - padB) * (1 - v / max);
  const every = Math.ceil(days.length / Math.max(1, Math.floor(w / (weekly ? 90 : 70))));
  const hd = hover != null ? days[hover] : null;
  return (
    <div className="fit" ref={ref} style={{ position: "relative" }}>
      <svg className="chart" viewBox={`0 0 ${w} ${h}`} width={w} height={h} style={{ direction: "ltr" }} role="img" aria-label={`גרף עמודות ${weekly ? "שבועי" : "יומי"}. מקסימום ${fmt(metric, max)}`}>
        <line x1={padX} x2={w - padX} y1={h - padB} y2={h - padB} stroke="currentColor" opacity={0.25} />
        <text x={padX} y={12} textAnchor="start">{fmt(metric, max)}</text>
        {days.map((d, i) => {
          const v = vals[i];
          const cx = w - padX - bw * i - bw / 2; // RTL: newest on the left end, oldest at the right
          const x = cx - barW / 2;
          const unknown = v == null && d.has_activity;
          return (
            <g key={d.day} onMouseEnter={() => setHover(i)} onMouseLeave={() => setHover(null)}>
              <rect x={cx - bw / 2} y={padT} width={bw} height={h - padT - padB} fill="transparent" />
              {v != null && v > 0 && <rect x={x} y={y(v)} width={barW} height={Math.max(1, h - padB - y(v))} rx={Math.min(4, barW / 2)} fill={d.partial || missing(d, metric) ? "var(--primary-2)" : "var(--primary)"} opacity={hover == null || hover === i ? 1 : 0.55} />}
              {unknown && <rect x={x + 0.5} y={h - padB - 24} width={barW - 1} height={23.5} rx={3} fill="none" stroke="var(--muted)" strokeDasharray="3 2" />}
              {i % every === 0 && <text x={cx} y={h - 6} textAnchor="middle">{lab(d.day)}</text>}
            </g>
          );
        })}
      </svg>
      {hd && (
        <div className="card" role="tooltip" style={{ position: "absolute", top: 4, insetInlineStart: 8, padding: "6px 10px", pointerEvents: "none" }}>
          <strong className="ltr">{weekly ? `שבוע ${weekLabel(hd.day)}` : dayLabel(hd.day)}</strong> · {fmt(metric, vals[hover!])}{missing(hd, metric) ? ` · ${missing(hd, metric)} בקשות בלי נתון` : ""}{hd.partial ? " · נתונים חלקיים" : ""} · {hd.requests} בקשות
        </div>
      )}
    </div>
  );
}

function DayTable({ days, metric, wall, weekly }: { days: DayPoint[]; metric: Metric; wall: boolean; weekly: boolean }) {
  const rows = [...days].reverse();
  const p = usePaged(rows, 38, 34);
  return (
    <>
      <div className="fit" ref={p.ref}>
        <table>
          <thead><tr><th>{weekly ? "שבוע" : "יום"}</th><th>ערך</th><th>בקשות</th><th>בלי נתון</th><th>הערה</th></tr></thead>
          <tbody>{p.slice.map((d) => <tr key={d.day}><td className="ltr">{weekly ? weekLabel(d.day) : dayLabel(d.day)}</td><td className="ltr">{fmt(metric, value(d, metric, wall))}</td><td className="ltr">{d.requests}</td><td className="ltr">{missing(d, metric)}</td><td>{d.partial ? "חלקי" : ""}</td></tr>)}</tbody>
        </table>
      </div>
      <Pager page={p.page} pages={p.pages} label={`עמוד ${p.page + 1} מתוך ${p.pages}`} onPage={p.setPage} />
    </>
  );
}
