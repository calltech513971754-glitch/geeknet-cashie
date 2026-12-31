//! The project summary, the reports, the tasks, the daily series and the lists all count the same work: assigned, by its
//! folder, added by hand, and without what was taken out by hand. A session id counts only together with its maker.
use geeknet_core::biz::WorkItem;
use geeknet_core::model::Observation;
use geeknet_core::projectsum::{ProjectRules, ProjectScope};
use geeknet_core::report::{render_html, ReportRequest, Snapshot};
use geeknet_core::store::{Filter, Store};
use geeknet_core::subs::{Conversation, ConversationQuery, NO_PROJECT};
use geeknet_core::timeline::SeriesFilter;
use geeknet_core::usage::NormalizedUsage;

struct World {
    s: Store,
    client: i64,
    site: i64,
    shop: i64,
    n: usize,
}

impl World {
    fn new() -> Self {
        let s = Store::open_in_memory().unwrap();
        let client = s.add_client("Client", "client", None, None).unwrap();
        let (site, shop) = (s.add_project(client, "Site", "adhoc").unwrap(), s.add_project(client, "Shop", "adhoc").unwrap());
        s.map_project(site, "folder", "site", "owner").unwrap();
        s.set_manual_rate("2026-01-01", "4", "test", "owner").unwrap();
        World { s, client, site, shop, n: 0 }
    }
    /// One request of one hour.
    fn put(&mut self, provider: &str, session: &str, folder: &str, day: &str, model: &str, cost: &str) {
        self.n += 1;
        self.s
            .ingest(&Observation {
                source: "t".into(),
                source_event_id: self.n.to_string(),
                provider: Some(provider.into()),
                session_id: Some(session.into()),
                project: Some(folder.into()),
                agent: Some(format!("{provider} tool")),
                model_reported: Some(model.into()),
                status: Some("ok".into()),
                started_at: Some(format!("{day}T10:00:00Z")),
                ended_at: Some(format!("{day}T11:00:00Z")),
                usage: NormalizedUsage { input_total: Some(100), output_total: Some(10), ..Default::default() },
                source_cost_usd: Some(cost.into()),
                ..Default::default()
            })
            .unwrap();
    }
    fn conv(&self, provider: &str, session: &str) -> Conversation {
        let all = self.s.list_conversations(&ConversationQuery { limit: Some(500), ..Default::default() }).unwrap().0;
        all.into_iter().find(|c| c.provider.as_deref() == Some(provider) && c.source_session_id == session).unwrap()
    }
    fn task(&self, project: i64, title: &str) -> i64 {
        self.s.add_work_item(&WorkItem { project_id: project, kind: "development".into(), title: title.into(), weight: "1".into(), ..Default::default() }, "owner").unwrap()
    }
    fn choose(&self, project: i64, id: &str, on: bool) {
        self.s.choose_project_conversations(&[project], &[id.to_string()], on, "owner").unwrap();
    }
    fn report(&self, project: Option<i64>) -> Snapshot {
        self.s.build_snapshot(&december(self.client, project)).unwrap()
    }
    fn total(&self, project: i64) -> Option<f64> {
        let c = self.s.project_costs(&ProjectScope { project_ids: vec![project], ..Default::default() }).unwrap();
        c.total.map(|t| t.sum.estimate_usd.unwrap().parse().unwrap())
    }
    fn listed(&self, project: i64) -> Vec<String> {
        let (l, n) = self.s.list_conversations(&ConversationQuery { project_ids: vec![project], ..Default::default() }).unwrap();
        assert_eq!(l.len() as i64, n);
        let mut v: Vec<String> = l.into_iter().map(|c| format!("{}:{}", c.provider.unwrap(), c.source_session_id)).collect();
        v.sort();
        v
    }
    fn live(&self, project: i64) -> usize {
        self.s.list_requests(&Filter { project_ids: vec![project], ..Default::default() }).unwrap().len()
    }
}

fn december(client: i64, project: Option<i64>) -> ReportRequest {
    ReportRequest { client_id: client, project_id: project, period_start: "2026-12-01".into(), period_end: "2026-12-31".into(), ai_exposure: "detailed".into(), show_internal_cost: true, ..Default::default() }
}

/// (by tool, on the tasks, AI hours)
fn numbers(s: &Snapshot) -> (f64, f64, Option<i64>) {
    let usd = |x: &Option<String>| x.as_deref().map_or(0.0, |x| x.parse::<f64>().unwrap());
    let tools = s.ai.as_ref().unwrap().by_tool.iter().map(|t| usd(&t.sum.api_usd) + usd(&t.sum.estimate_usd)).sum();
    (tools, s.items.iter().map(|i| usd(&i.ai_cost_usd)).sum(), s.totals.ai_cumulative_secs.map(|x| x / 3600))
}

#[test]
fn a_conversation_taken_out_by_hand_is_out_of_the_task_and_of_the_time_too() {
    let mut w = World::new();
    w.put("anthropic", "a", "site", "2026-12-05", "m1", "77");
    let (id, task) = (w.conv("anthropic", "a").id, w.task(w.site, "Form"));
    w.s.assign_conversation(&id, Some(w.site), Some(task), "owner").unwrap();
    assert_eq!(numbers(&w.report(Some(w.site))), (77.0, 77.0, Some(1)));
    w.choose(w.site, &id, false);
    let r = w.report(Some(w.site));
    assert_eq!(numbers(&r), (0.0, 0.0, None));
    assert!(r.ai.as_ref().unwrap().total.is_none() && r.totals.ai_cost_usd.is_none() && r.items[0].ai_models.is_empty());
    assert!(!render_html(&r, "full").contains("77.00"));
}

#[test]
fn a_conversation_added_by_hand_brings_its_time_and_its_cost() {
    let mut w = World::new();
    w.put("anthropic", "far", "elsewhere", "2026-12-05", "m1", "5");
    w.choose(w.site, &w.conv("anthropic", "far").id, true);
    let r = w.report(Some(w.site));
    assert_eq!(numbers(&r), (5.0, 0.0, Some(1)));
    assert_eq!((r.totals.ai_cost_usd.as_deref(), r.totals.ai_cost_ils.as_deref(), r.totals.ai_wall_secs), (Some("5"), Some("20"), Some(3600)));
    let day = |project: i64| w.s.daily_series(&SeriesFilter { from: "2026-12-05".into(), to: "2026-12-05".into(), project_id: Some(project), ..Default::default() }).unwrap().totals;
    assert_eq!((day(w.site).requests, day(w.site).cost_usd.as_deref(), day(w.shop).requests), (1, Some("5"), 0), "the daily series agrees");
}

#[test]
fn the_same_session_id_at_two_makers_is_two_conversations() {
    let mut w = World::new();
    w.put("anthropic", "same", "site", "2026-12-05", "claude-m", "3");
    w.put("openai", "same", "elsewhere", "2026-12-06", "gpt-m", "50");
    let task = w.task(w.site, "Form");
    w.s.assign_conversation(&w.conv("anthropic", "same").id, Some(w.site), Some(task), "owner").unwrap();
    let r = w.report(Some(w.site));
    assert_eq!(numbers(&r), (3.0, 3.0, Some(1)));
    assert_eq!(r.items[0].ai_models, ["claude-m"]);
    let on_task = SeriesFilter { from: "2026-12-01".into(), to: "2026-12-31".into(), work_item_id: Some(task), ..Default::default() };
    assert_eq!(w.s.daily_series(&on_task).unwrap().totals.cost_usd.as_deref(), Some("3"));
}

#[test]
fn the_models_of_a_task_are_those_of_the_period_without_examples() {
    let mut w = World::new();
    w.put("anthropic", "a", "site", "2026-11-10", "old-model", "1");
    w.put("anthropic", "a", "site", "2026-12-10", "new-model", "1");
    w.s.ingest(&Observation { demo: true, source: "d".into(), source_event_id: "d1".into(), provider: Some("anthropic".into()), session_id: Some("a".into()), project: Some("site".into()), model_reported: Some("demo-model".into()), started_at: Some("2026-12-10T10:00:00Z".into()), ..Default::default() })
        .unwrap();
    let task = w.task(w.site, "Form");
    w.s.assign_conversation(&w.conv("anthropic", "a").id, Some(w.site), Some(task), "owner").unwrap();
    assert_eq!(w.report(Some(w.site)).items[0].ai_models, ["new-model"]);
}

#[test]
fn time_without_overlaps_has_none_between_projects_either() {
    let mut w = World::new();
    w.put("anthropic", "a", "site", "2026-12-05", "m", "1");
    w.put("anthropic", "b", "elsewhere", "2026-12-05", "m", "1");
    w.s.assign_conversations(&[w.conv("anthropic", "b").id], Some(w.shop), "owner").unwrap();
    let t = w.report(None).totals;
    assert_eq!((t.ai_cumulative_secs, t.ai_wall_secs), (Some(7200), Some(3600)));
}

#[test]
fn assigning_again_brings_back_what_was_taken_out() {
    let mut w = World::new();
    w.put("anthropic", "a", "site", "2026-12-05", "m", "7");
    w.put("anthropic", "b", "elsewhere", "2026-12-05", "m", "2");
    let (a, b) = (w.conv("anthropic", "a").id, w.conv("anthropic", "b").id);
    // one at a time, and several together
    w.choose(w.site, &a, false);
    assert_eq!(w.total(w.site), None);
    w.s.assign_conversation(&a, Some(w.site), None, "owner").unwrap();
    assert_eq!(w.total(w.site), Some(7.0));
    w.choose(w.site, &a, false);
    w.s.assign_conversations(&[a.clone(), b.clone()], Some(w.site), "owner").unwrap();
    assert_eq!(w.total(w.site), Some(9.0));
    assert_eq!(w.s.project_rules(w.site).unwrap(), ProjectRules::default());
    // a move takes it out of the project it was added to by hand
    w.s.assign_conversations(std::slice::from_ref(&b), None, "owner").unwrap();
    w.choose(w.site, &b, true);
    w.s.assign_conversation(&b, Some(w.shop), None, "owner").unwrap();
    assert_eq!((w.total(w.site), w.total(w.shop)), (Some(7.0), Some(2.0)));
    // but another task in the same project is not a move
    w.choose(w.site, &b, true);
    let task = w.task(w.shop, "Cart");
    w.s.assign_conversation(&b, Some(w.shop), Some(task), "owner").unwrap();
    assert_eq!((w.total(w.site), w.total(w.shop)), (Some(9.0), Some(2.0)));
    // "to no project" leaves nothing by hand; its folder still decides, and there it stays out if it was taken out
    w.s.assign_conversations(std::slice::from_ref(&b), None, "owner").unwrap();
    assert_eq!((w.total(w.site), w.total(w.shop)), (Some(7.0), None));
    w.choose(w.site, &a, false);
    w.s.assign_conversations(std::slice::from_ref(&a), None, "owner").unwrap();
    assert_eq!(w.total(w.site), None);
}

#[test]
fn the_filter_by_project_lists_what_the_summary_counts() {
    let mut w = World::new();
    w.put("anthropic", "a", "site", "2026-12-05", "m", "7");
    w.put("openai", "a", "elsewhere", "2026-12-05", "m", "2");
    w.put("xai", "x", "elsewhere", "2026-12-05", "m", "1");
    let (a, added) = (w.conv("anthropic", "a").id, w.conv("openai", "a").id);
    w.choose(w.site, &added, true);
    assert_eq!((w.listed(w.site), w.live(w.site)), (vec!["anthropic:a".to_string(), "openai:a".into()], 2));
    assert_eq!((w.listed(NO_PROJECT), w.listed(w.shop).len(), w.live(w.shop)), (vec!["xai:x".to_string()], 0, 0));
    let row = w.conv("openai", "a");
    assert_eq!((row.project_id, row.added_to, row.taken_out), (None, vec![(w.site, "Client · Site".to_string())], false));
    w.choose(w.site, &a, false);
    assert_eq!((w.listed(w.site), w.live(w.site)), (vec!["openai:a".to_string()], 1));
    assert!(w.conv("anthropic", "a").taken_out);
    assert_eq!(w.listed(NO_PROJECT), ["anthropic:a", "xai:x"], "no project counts it, so it can still be found");
    // the list and the summary have the same members
    let c = w.s.project_costs(&ProjectScope { project_ids: vec![w.site], ..Default::default() }).unwrap();
    assert_eq!(c.total.unwrap().sum.requests as usize, w.live(w.site));
}

#[test]
fn a_period_that_is_too_long_is_explained_in_hebrew() {
    let w = World::new();
    w.task(w.site, "Form");
    let long = |from: &str, to: &str| w.s.build_snapshot(&ReportRequest { period_start: from.into(), period_end: to.into(), ..december(w.client, Some(w.site)) }).unwrap_err().to_string();
    let hebrew = |e: String| e.trim_start_matches("invalid: ").chars().all(|c| !c.is_ascii_alphabetic());
    let e = long("2024-01-01", "2026-12-31");
    assert!(e.contains("400") && hebrew(e.clone()), "{e}");
    assert!(hebrew(long("2026-12-31", "2026-12-01")) && hebrew(long("", "2026-12-01")));
    let e = w.s.daily_series(&SeriesFilter { from: "2024-01-01".into(), to: "2026-12-31".into(), ..Default::default() }).unwrap_err().to_string();
    assert!(hebrew(e));
    assert!(w.s.build_snapshot(&ReportRequest { period_start: "2026-01-01".into(), ..december(w.client, Some(w.site)) }).is_ok(), "a year is fine");
}
