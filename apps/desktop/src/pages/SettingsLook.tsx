// Settings → "Look and accessibility": theme and own colour, text, language, the two bars and accessibility.
// Every choice is saved at once; each part goes back to its own default without touching the others.
import { Accessibility, ArrowDown, ArrowUp, Eye, EyeOff, Languages, Palette, PanelBottom, PanelRight, RotateCcw, Type, type LucideIcon } from "lucide-react";
import { useContext, useEffect, useState, type ReactNode } from "react";
import { a11yKeys, defaultAppearance, fonts, loadAppearance, ownColour, saveAppearance, SCALE_MAX, SCALE_MIN, themes, type Appearance, type Density, type Theme } from "../appearance";
import { clampSize, moveScreen, resetDock, resetRail, setDock, setRail, SIZE_MAX, SIZE_MIN, useBars } from "../bars";
import { places } from "../components/Dock";
import { firstLang, langs, LangCtx, SetLangCtx, useT, type Key } from "../i18n";
import { screens, type RailPage } from "../screens";

export type LookPart = "colours" | "text" | "lang" | "dock" | "rail" | "a11y";
const parts: [LookPart, Key, LucideIcon][] = [
  ["colours", "s_colours", Palette], ["text", "s_text", Type], ["lang", "s_lang", Languages], ["dock", "s_dock", PanelBottom], ["rail", "s_rail", PanelRight], ["a11y", "s_a11y", Accessibility],
];
const themeNames: Record<Theme, Key | null> = { geeknet: null, light: "th_light", clean: "th_clean", dark: "th_dark" };

/** One line of a setting: its name and its controls. */
function Line({ label, children }: { label: string; children: ReactNode }) {
  return <div className="set-row" role="group" aria-label={label}><b>{label}</b><div className="set-controls">{children}</div></div>;
}
function Choice({ on, pick, children, lang }: { on: boolean; pick: () => void; children: ReactNode; lang?: string }) {
  return <button type="button" className="btn choice" aria-pressed={on} onClick={pick} lang={lang}>{children}</button>;
}
function Tick({ on, set, children }: { on: boolean; set: (v: boolean) => void; children: ReactNode }) {
  return <label className="tick"><input type="checkbox" checked={on} onChange={(e) => set(e.target.checked)} /> <span>{children}</span></label>;
}
function Slide({ id, label, min, max, step, value, set }: { id: string; label: string; min: number; max: number; step: number; value: number; set: (v: number) => void }) {
  return <div className="set-row"><label htmlFor={id}>{label}</label><div className="set-controls"><input id={id} type="range" min={min} max={max} step={step} value={value} aria-valuetext={`${value}%`} onChange={(e) => set(Number(e.target.value))} /><bdi>{value}%</bdi></div></div>;
}

export function SettingsLook({ open = null, say }: { open?: { part: LookPart } | null; say: (m: string | null) => void }) {
  const t = useT();
  const lang = useContext(LangCtx), setLang = useContext(SetLangCtx);
  const [part, setPart] = useState<LookPart>(open?.part ?? "colours");
  const [a, setA] = useState<Appearance>(loadAppearance);
  const { dock, rail } = useBars();
  useEffect(() => { if (open) setPart(open.part); }, [open]);
  const set = (p: Partial<Appearance>) => { const n = { ...a, ...p }; setA(n); saveAppearance(n); say(null); };
  const reset = (f: () => void) => (
    <div className="set-foot"><button type="button" className="btn quiet" onClick={() => { f(); say(t("was_reset")); }}><RotateCcw size={16} aria-hidden /> {t("to_default")}</button></div>
  );
  const back = (...keys: (keyof Appearance)[]) => reset(() => set(Object.fromEntries(keys.map((k) => [k, structuredClone(defaultAppearance[k])]))));

  const own = a.own ? ownColour(a.own, a.theme) : null;
  const body: Record<LookPart, () => ReactNode> = {
    colours: () => <>
      <Line label={t("theme")}>
        {(Object.keys(themes) as Theme[]).map((k) => (
          <Choice key={k} on={a.theme === k} pick={() => set({ theme: k })}>
            <span className="swatch" aria-hidden><i style={{ background: themes[k].bg }} /><i style={{ background: themes[k].button }} /></span>{themeNames[k] ? t(themeNames[k]) : "GeekNet"}
          </Choice>
        ))}
      </Line>
      <Line label={t("own")}>
        <input type="color" aria-label={t("own")} value={a.own || themes[a.theme].button} onChange={(e) => set({ own: e.target.value })} />
        <span className={own && own.seen < 3 ? "warn-text" : "hint"} role="status">{!own ? t("own_none") : a.a11y.contrast ? t("own_hc") : t(own.seen < 3 ? "own_low" : "own_ok", own.seen.toFixed(1))}</span>
      </Line>
      {back("theme", "own")}
    </>,
    text: () => <>
      <Slide id="look-scale" label={t("scale")} min={SCALE_MIN} max={SCALE_MAX} step={5} value={a.scale} set={(v) => set({ scale: v })} />
      <div className="set-row"><label htmlFor="look-font">{t("font")}</label><div className="set-controls">
        <select id="look-font" value={a.font} onChange={(e) => set({ font: e.target.value })}>{fonts.map((f) => <option key={f} value={f}>{f || t("font_def")}</option>)}</select>
      </div></div>
      <Line label={t("density")}>{(["compact", "normal", "comfortable"] as Density[]).map((d) => <Choice key={d} on={a.density === d} pick={() => set({ density: d })}>{t(`d_${d}` as Key)}</Choice>)}</Line>
      <Line label={t("sample")}><div className="look-sample"><p>{t("sample_line")}</p><p><bdi className="ltr">name@example.com</bdi> · <bdi className="ltr">1,234,567</bdi> · <bdi className="ltr">$12.40</bdi></p></div></Line>
      {back("scale", "font", "density")}
    </>,
    lang: () => <>
      <Line label={t("s_lang")}>{langs.map(([v, l]) => <Choice key={v} on={lang === v} pick={() => setLang(v)} lang={v}>{l}</Choice>)}</Line>
      {reset(() => { localStorage.removeItem("lang"); setLang(firstLang()); })}
    </>,
    dock: () => <>
      <p className="hint">{t("dock_help")}</p>
      <Line label={t("place")}>{places.map(([k, l, Icon]) => <Choice key={k} on={dock.at === k} pick={() => setDock({ at: k, pos: 0.5 })}><Icon size={16} aria-hidden /> {t(l)}</Choice>)}</Line>
      {dock.at === "free" ? <p className="hint">{t("dock_free_note")}</p>
        : <Slide id="dock-pos" label={t("along")} min={0} max={100} step={5} value={Math.round(dock.pos * 100)} set={(v) => setDock({ pos: v / 100 })} />}
      <Slide id="dock-size" label={t("bar_size")} min={SIZE_MIN} max={SIZE_MAX} step={5} value={dock.size} set={(v) => setDock({ size: clampSize(v) })} />
      <Line label={t("behaviour")}>
        <Tick on={dock.auto} set={(auto) => setDock({ auto })}>{t("dock_auto")}</Tick>
        <Tick on={dock.lock} set={(lock) => setDock({ lock })}>{t("dock_lock")}</Tick>
      </Line>
      {reset(resetDock)}
    </>,
    rail: () => <>
      <Line label={t("side")}>
        <Choice on={rail.side === "start"} pick={() => setRail({ side: "start" })}>{t(lang === "en" ? "p_left" : "p_right")}</Choice>
        <Choice on={rail.side === "end"} pick={() => setRail({ side: "end" })}>{t(lang === "en" ? "p_right" : "p_left")}</Choice>
      </Line>
      <Line label={t("rail_items")}>
        <ol className="order-list">
          {rail.order.map((p, i) => {
            const s = screens[p], name = t(s.name), off = rail.off.includes(p);
            const move = (by: -1 | 1) => setRail({ order: moveScreen({ ...rail, off: [] }, p as RailPage, by) });
            return (
              <li key={p} className={off ? "off" : ""} data-testid={`order-${p}`}>
                <s.icon size={18} aria-hidden /><span>{name}</span>
                <button type="button" className="btn icon-only" aria-label={`${t("move_up")}: ${name}`} title={t("move_up")} disabled={i === 0} onClick={() => move(-1)}><ArrowUp size={16} aria-hidden /></button>
                <button type="button" className="btn icon-only" aria-label={`${t("move_down")}: ${name}`} title={t("move_down")} disabled={i === rail.order.length - 1} onClick={() => move(1)}><ArrowDown size={16} aria-hidden /></button>
                <button type="button" className="btn icon-only" aria-label={`${t(off ? "show" : "hide")}: ${name}`} title={t(off ? "show" : "hide")} onClick={() => setRail({ off: off ? rail.off.filter((x) => x !== p) : [...rail.off, p] })}>{off ? <EyeOff size={16} aria-hidden /> : <Eye size={16} aria-hidden />}</button>
              </li>
            );
          })}
        </ol>
      </Line>
      <p className="hint">{t("rail_help")}</p>
      {reset(resetRail)}
    </>,
    a11y: () => <>
      <div className="ticks">{a11yKeys.map((k) => <Tick key={k} on={a.a11y[k]} set={(v) => set({ a11y: { ...a.a11y, [k]: v } })}>{t(`a_${k}` as Key)}</Tick>)}</div>
      <p className="hint">{t("a_keys")}</p>
      {back("a11y")}
    </>,
  };
  return (
    <div className="look">
      <nav className="look-nav" aria-label={t("set_look")}>
        {parts.map(([k, l, Icon]) => <button key={k} type="button" aria-current={part === k ? "true" : undefined} onClick={() => { setPart(k); say(null); }}><Icon size={18} aria-hidden /> <span>{t(l)}</span></button>)}
      </nav>
      <section className="card look-part">
        <h3>{t(parts.find(([k]) => k === part)![1])}</h3>
        {body[part]()}
        <p className="hint">{t("look_saved")}</p>
      </section>
    </div>
  );
}
