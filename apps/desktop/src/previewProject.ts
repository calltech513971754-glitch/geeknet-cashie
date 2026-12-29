// Browser-preview answers for the conversations filter and the project summary. DEMO data, counted the way the app counts.
import type { BizOverview, Conversation, ConversationCost, ConvQuery, CostRow, ProjectCosts, ProjectRules, ProjectScope, ProjectView, WorkRow } from "./bizApi";

export type ProjectDemo = { conversations: Conversation[]; overview: BizOverview; items: WorkRow[] };
const rules: Record<number, ProjectRules> = {};
let view: ProjectView = { parts: ["tool", "account", "month", "conversation"], columns: ["requests", "tokens", "api_usd", "estimate_usd"], sort: "value" };
const keyOf = (c: Conversation) => `${c.provider ?? ""}|${c.tool ?? ""}`;
const local = (iso: string) => new Date(iso).toLocaleDateString("en-CA", { timeZone: "Asia/Jerusalem" });

export function previewProject(cmd: string, args: Record<string, unknown>, { conversations, overview, items }: ProjectDemo): { hit: boolean; value?: unknown } {
  const ok = (value?: unknown) => ({ hit: true, value: value ?? null });
  const byFolder = (c: Conversation) => (c.project_id == null ? overview.projects.find((p) => p.mappings.some(([k, v]) => k === "folder" && v === c.folder)) ?? null : null);
  const own = (c: Conversation) => c.project_id ?? byFolder(c)?.id ?? 0;
  const ruleOf = (id: number) => (rules[id] ??= { include: [], exclude: [] });
  const addedTo = (c: Conversation) => overview.projects.filter((p) => ruleOf(p.id).include.includes(c.id));
  const takenOut = (c: Conversation) => ruleOf(own(c)).exclude.includes(c.id);
  const shown = (c: Conversation): Conversation => {
    const p = byFolder(c);
    return { ...c, folder_project_id: p?.id ?? null, folder_project_name: p?.name ?? null, folder_client_name: p?.client_name ?? null, added_to: addedTo(c).map((x) => [x.id, `${x.client_name} · ${x.name}`]), taken_out: takenOut(c) };
  };
  /** The projects whose summary counts it; [0] = none. */
  const counted = (c: Conversation) => { const l = [...(own(c) && !takenOut(c) ? [own(c)] : []), ...addedTo(c).map((p) => p.id)]; return l.length ? l : [0]; };
  switch (cmd) {
    case "list_conversations": {
      const q = (args.query ?? {}) as ConvQuery;
      const any = <T,>(l: T[] | undefined, x: T) => !l?.length || l.includes(x);
      const f = conversations.map(shown).filter((c) => (!q.q || [c.title, c.folder, c.project_name, c.account_label].some((x) => x?.includes(q.q!))) && (!q.provider || c.provider === q.provider)
        && (!q.project_ids?.length || counted(c).some((p) => q.project_ids!.includes(p))) && any(q.tools, keyOf(c)) && any(q.accounts, c.account_label ?? "") && (!q.from || local(c.updated_at) >= q.from) && (!q.to || local(c.created_at) <= q.to));
      return ok({ items: f.slice(q.offset ?? 0, (q.offset ?? 0) + (q.limit ?? 50)), total: f.length });
    }
    case "conversation_filters": {
      const count = (keys: string[]) => [...new Set(keys)].map((k) => [k, keys.filter((x) => x === k).length] as const);
      return ok({
        tools: count(conversations.map(keyOf)).map(([key, n]) => ({ key, provider: key.split("|")[0] || null, tool: key.split("|")[1] || null, conversations: n })),
        accounts: count(conversations.map((c) => c.account_label ?? "")).map(([a, n]) => ({ label: a || null, providers: ["anthropic", "openai"], conversations: n })),
      });
    }
    case "assign_conversations": {
      const ids = args.ids as string[], p = overview.projects.find((x) => x.id === args.projectId) ?? null;
      for (const c of conversations.filter((x) => ids.includes(x.id))) for (const r of Object.values(rules)) { r.include = r.include.filter((x) => x !== c.id); if (p) r.exclude = r.exclude.filter((x) => x !== c.id); }
      for (const c of conversations.filter((x) => ids.includes(x.id))) Object.assign(c, { project_id: p?.id ?? null, project_name: p?.name ?? null, client_name: p?.client_name ?? null });
      return ok(ids.length);
    }
    case "map_project": {
      const p = overview.projects.find((x) => x.id === args.projectId), folder = String(args.value);
      p?.mappings.push(["folder", folder]);
      overview.unmapped_folders = overview.unmapped_folders.filter(([f]) => f !== folder);
      return ok();
    }
    case "unmap_project": {
      const folder = String(args.value);
      for (const p of overview.projects) p.mappings = p.mappings.filter(([, v]) => v !== folder);
      overview.unmapped_folders = [...overview.unmapped_folders, [folder, 12]];
      return ok();
    }
    case "project_view": return ok(view);
    case "save_project_view": view = args.view as ProjectView; return ok();
    case "project_rules": return ok(ruleOf(args.projectId as number));
    case "save_project_rules": rules[args.projectId as number] = args.rules as ProjectRules; return ok(args.rules);
    case "choose_project_conversations": {
      const projects = args.projectIds as number[];
      for (const id of args.ids as string[]) {
        const auto = own(conversations.find((c) => c.id === id)!);
        if (args.on && projects.length > 1 && !projects.some((p) => p === auto || ruleOf(p).include.includes(id))) throw new Error("choose one project for a conversation from elsewhere");
        for (const p of projects) {
          const r = ruleOf(p);
          r.include = r.include.filter((x) => x !== id); r.exclude = r.exclude.filter((x) => x !== id);
          if (args.on && auto !== p && projects.length === 1) r.include.push(id);
          if (!args.on && auto === p) r.exclude.push(id);
        }
      }
      return ok();
    }
    case "export_project_csv": throw new Error("תצוגת דפדפן: ייצוא זמין רק באפליקציה");
    case "project_costs": return ok(costs(args.scope as ProjectScope));
    default: return { hit: false };
  }

  function costs({ project_ids, from, to }: ProjectScope): ProjectCosts {
    const row = (key: string, label: string | null, provider: string | null, list: Conversation[]): CostRow => {
      const known = list.filter((c) => c.tokens_known != null), requests = (l: Conversation[]) => l.reduce((n, c) => n + c.requests, 0);
      const usd = (api: boolean) => { const l = known.filter((c) => (c.provider === "openai") === api); return l.length ? l.reduce((n, c) => n + (c.tokens_known ?? 0) / 20000, 0) : null; };
      const [a, e] = [usd(true), usd(false)], missing = requests(list.filter((c) => c.tokens_known == null));
      return { key, label, provider, api_ils: a == null ? null : (a * 3.7).toFixed(2), estimate_ils: e == null ? null : (e * 3.7).toFixed(2),
        sum: { requests: requests(list), tokens: known.length ? known.reduce((n, c) => n + (c.tokens_known ?? 0), 0) : null, requests_without_tokens: missing, requests_without_cost: missing, api_usd: a?.toFixed(2) ?? null, estimate_usd: e?.toFixed(2) ?? null } };
    };
    const all = conversations.flatMap((c): (Conversation & { choice: ConversationCost["choice"] })[] => {
      if ((from && local(c.updated_at) < from) || (to && local(c.updated_at) > to)) return [];
      const inn = project_ids.map((p) => (ruleOf(p).exclude.includes(c.id) ? "removed" : ruleOf(p).include.includes(c.id) ? "added" : own(c) === p ? "auto" : null));
      const choice = (["auto", "added", "removed"] as const).find((x) => inn.includes(x));
      return choice ? [{ ...c, choice }] : [];
    });
    const used = all.filter((c) => c.choice !== "removed");
    const by = (key: (c: Conversation) => string, label: (c: Conversation) => string | null, maker = true) =>
      [...new Set(used.map(key))].map((k) => { const l = used.filter((c) => key(c) === k); return row(k, label(l[0]), maker ? l[0].provider : null, l); }).sort((a, b) => b.sum.requests - a.sum.requests);
    const task = (c: Conversation) => items.find((i) => i.item.id === c.work_item_id)?.item;
    return {
      total: used.length ? row("total", null, null, used) : null,
      by_tool: by(keyOf, (c) => c.tool), by_account: by((c) => `${c.provider}|${c.account_label}`, (c) => c.account_label), by_model: by((c) => `${c.provider}|m`, (c) => (c.provider === "openai" ? "gpt-demo" : "claude-sonnet-5-6")),
      by_month: by((c) => local(c.updated_at).slice(0, 7), (c) => local(c.updated_at).slice(0, 7), false).sort((a, b) => a.key.localeCompare(b.key)),
      by_task: by((c) => String(c.work_item_id ?? ""), (c) => { const t = task(c); return t ? `${t.code} · ${t.title}` : null; }, false),
      by_conversation: all.map((c) => ({ ...row(c.id, c.title, c.provider, [c]), choice: c.choice, tool: c.tool, account: c.account_label, accounts: 1, last_day: local(c.updated_at) }))
        .sort((a, b) => Number(a.choice === "removed") - Number(b.choice === "removed") || b.sum.requests - a.sum.requests),
    };
  }
}
