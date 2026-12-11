import { Trash2 } from "lucide-react";
import { useEffect, useState } from "react";
import { api } from "../api";
import { Card, Empty } from "../components/common";
import { money } from "../format";
import type { BudgetStatus } from "../types";

export function Budgets() {
  const [list, setList] = useState<BudgetStatus[]>([]);
  const [name, setName] = useState("");
  const [scope, setScope] = useState("all");
  const [value, setValue] = useState("");
  const [period, setPeriod] = useState<"day" | "month">("month");
  const [limit, setLimit] = useState("200");
  const [hard, setHard] = useState(false);
  const [err, setErr] = useState<string | null>(null);
  const load = () => api.budgetStatus().then(setList).catch((e) => setErr(String(e)));
  useEffect(() => { load(); }, []);
  const add = async () => {
    setErr(null);
    try {
      await api.addBudget({ id: 0, name, scope_kind: scope, scope_value: scope === "all" ? null : value, period, limit_amount: limit, currency: "USD", thresholds: [50, 80, 100], hard_block: hard });
      setName(""); load();
    } catch (e) { setErr(String(e)); }
  };
  return (
    <>
      <div className="page-head"><h2>תקציבים</h2></div>
      <Card title="תקציב חדש">
        <div className="form">
          <label>שם<input value={name} onChange={(e) => setName(e.target.value)} /></label>
          <label>היקף
            <select value={scope} onChange={(e) => setScope(e.target.value)}>
              <option value="all">הכל</option><option value="provider">ספק</option><option value="account">חשבון</option><option value="model">מודל</option>
              <option value="machine">מחשב</option><option value="project">פרויקט</option><option value="agent">סוכן</option>
            </select>
          </label>
          {scope !== "all" && <label>ערך<input className="ltr" value={value} onChange={(e) => setValue(e.target.value)} placeholder={scope === "provider" ? "anthropic / openai / google / xai" : ""} /></label>}
          <label>תקופה<select value={period} onChange={(e) => setPeriod(e.target.value as "day" | "month")}><option value="day">יום</option><option value="month">חודש</option></select></label>
          <label>מגבלה (USD)<input className="ltr" inputMode="decimal" value={limit} onChange={(e) => setLimit(e.target.value)} /></label>
          <label style={{ flexDirection: "row", alignItems: "center", gap: 8 }}><input type="checkbox" checked={hard} onChange={(e) => setHard(e.target.checked)} /> חסם קשיח</label>
          <button className="btn primary" onClick={add} disabled={!name.trim() || !/^\d+(\.\d+)?$/.test(limit) || (scope !== "all" && !value.trim())}>הוסף</button>
        </div>
        <p className="hint">ספי התרעה: 50%, 80%, 100%. חסם קשיח חל רק על בקשות שעוברות בבקרת המערכת (שמירת תקציב אטומית לפני שליחה). על פעילות חיצונית יש התראה בלבד. בקשות שכבר יצאו עשויות לחרוג.</p>
        {err && <div className="err">{err}</div>}
      </Card>
      <Card title="מצב תקציבים">
        {list.length === 0 ? <Empty>אין תקציבים</Empty> : list.map((b) => (
          <div key={b.budget.id} style={{ marginBottom: 14 }}>
            <div className="row space">
              <strong>{b.budget.name}</strong>
              <span className="hint">{b.budget.scope_kind}{b.budget.scope_value ? `: ${b.budget.scope_value}` : ""} · {b.budget.period === "day" ? "יומי" : "חודשי"} · {b.budget.hard_block ? "חסם קשיח" : "התראה בלבד"}</span>
              <button className="btn" onClick={() => api.deleteBudget(b.budget.id).then(load)} aria-label="מחק תקציב"><Trash2 size={14} /></button>
            </div>
            <div className="row">
              <div className="progress" style={{ flex: 1 }}><div style={{ width: `${Math.min(100, b.percent ?? 0)}%` }} /></div>
              <span className="ltr">{money(b.spent_known)} / {money(b.budget.limit_amount)}{Number(b.reserved) > 0 ? ` (+${money(b.reserved)} שמור)` : ""}</span>
            </div>
            {b.crossed_thresholds.length > 0 && <div className="err">חצה {b.crossed_thresholds.join("%, ")}%</div>}
            {b.requests_without_cost > 0 && <div className="hint">{b.requests_without_cost} בקשות ללא עלות ידועה לא נספרו — הסכום עשוי להיות חלקי</div>}
          </div>
        ))}
      </Card>
    </>
  );
}
