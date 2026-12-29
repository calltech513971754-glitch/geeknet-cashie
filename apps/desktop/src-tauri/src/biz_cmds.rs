//! Desktop commands for the business layer: subscriptions + ON/OFF, conversations, clients,
//! projects, work items, time and hour bank, exchange rates, daily series, branding, reports and
//! the background loop guard. Sensitive actions are recorded in the audit log by the store.

use super::report_cmds::in_background;
use super::{err, AppState, CmdResult};
use geeknet_core::biz::{Client, Contract, WorkItem};
use geeknet_core::brand::Branding;
use geeknet_core::guard::GuardConfig;
use geeknet_core::projectsum::{ProjectCosts, ProjectRules, ProjectScope, ProjectView};
use geeknet_core::report::ReportRequest;
use geeknet_core::subs::{ConversationQuery, Subscription};
use geeknet_core::timeline::SeriesFilter;
use serde_json::{json, Value};
use tauri::{AppHandle, Emitter, Manager, State};

/// The desktop app has one local user; roles are still checked by the store (see Settings → roles).
pub(crate) const ACTOR: &str = "owner";

fn since_days(days: i64) -> String {
    (chrono::Utc::now() - chrono::Duration::days(days)).to_rfc3339()
}

// ------------------------------------------------------------------ subscriptions

#[tauri::command]
pub fn subscriptions_overview(state: State<AppState>) -> CmdResult<Value> {
    state.store(|s| {
        let subs = s.list_subscriptions(false)?;
        let links = s.subscription_links()?;
        let mut out = vec![];
        for sub in subs {
            let power = s.power_state(&sub.id)?;
            let today = s.subscription_usage(&sub.id, &since_days(1))?;
            let month = s.subscription_usage(&sub.id, &since_days(30))?;
            let l: Vec<_> = links.iter().filter(|l| l.subscription_id == sub.id).cloned().collect();
            out.push(json!({ "subscription": sub, "power": power, "usage_24h": today, "usage_30d": month, "links": l }));
        }
        Ok(json!({ "items": out, "pending": s.unattributed_accounts()? }))
    })
}

#[tauri::command]
pub fn add_subscription(state: State<AppState>, sub: Subscription) -> CmdResult<Subscription> {
    state.store(|s| s.add_subscription(&sub))
}

#[tauri::command]
pub fn update_subscription(state: State<AppState>, sub: Subscription) -> CmdResult<()> {
    state.store(|s| s.update_subscription(&sub))
}

#[tauri::command]
pub fn link_subscription(state: State<AppState>, id: String, kind: String, value: String) -> CmdResult<()> {
    state.store(|s| s.link_subscription(&id, &kind, &value))
}

#[tauri::command]
pub fn delete_subscription(state: State<AppState>, id: String) -> CmdResult<()> {
    state.store(|s| s.delete_subscription(&id))
}

#[tauri::command]
pub fn unlink_subscription(state: State<AppState>, kind: String, value: String) -> CmdResult<()> {
    state.store(|s| s.unlink_subscription(&kind, &value))
}

/// ON/OFF for one subscription. OFF: 1) store the policy, 2) the gateway and Claude Code gate refuse
/// new requests from now on, 3) stop this subscription's managed runs (bounded, verified per run),
/// 4) record each result. Other subscriptions are untouched. ON never restarts stopped work.
#[tauri::command]
pub async fn set_subscription_power(app: AppHandle, state: State<'_, AppState>, id: String, on: bool, reason: Option<String>) -> CmdResult<Value> {
    state.store(|s| s.set_subscription_power(&id, on, ACTOR, reason.as_deref()))?;
    let mut results = vec![];
    if on {
        state.store(|s| s.record_power_result(&id, "policy", "subscription", "policy_on", None))?;
    } else {
        state.store(|s| s.record_power_result(&id, "policy", "subscription", "policy_off", Some("new requests are refused on controlled channels")))?;
        let runs = state.store(|s| s.runs_of_subscription(&id))?;
        let timeout = state.store(|s| s.guard_config(&[format!("sub:{id}")]))?.stop_timeout_secs.clamp(1, 60) as u64;
        for r in runs {
            let outcome = super::stop_one(&state, &r, timeout, "subscription_off");
            let (o, d) = match &outcome {
                Ok(label) => ("stopped_local", label.clone()),
                Err(e) => ("stop_failed", e.clone()),
            };
            state.store(|s| s.set_run_stop_info(&r, "subscription_off", None))?;
            state.store(|s| s.record_power_result(&id, "managed_runs", &r, o, Some(&d)))?;
            results.push(json!({ "run": r, "outcome": o, "detail": d }));
        }
    }
    let _ = app.emit("data-changed", ());
    let ps = state.store(|s| s.power_state(&id))?;
    Ok(json!({ "power": ps, "results": results }))
}

// ------------------------------------------------------------------ conversations

#[tauri::command]
pub fn list_conversations(state: State<AppState>, query: ConversationQuery) -> CmdResult<Value> {
    state.store(|s| {
        let (items, total) = s.list_conversations(&query)?;
        Ok(json!({ "items": items, "total": total }))
    })
}

#[tauri::command]
pub fn conversation_filters(state: State<AppState>) -> CmdResult<geeknet_core::subs::ConversationFilters> {
    state.store(|s| s.conversation_filters())
}

#[tauri::command]
pub fn assign_conversations(state: State<AppState>, ids: Vec<String>, project_id: Option<i64>) -> CmdResult<usize> {
    state.store(|s| s.assign_conversations(&ids, project_id, ACTOR))
}

/// How much chosen conversations add up to (API money and the subscription estimate apart).
#[tauri::command]
pub fn conversation_sum(state: State<AppState>, ids: Vec<String>) -> CmdResult<geeknet_core::convsum::SumResult> {
    state.store(|s| s.conversation_sum(&ids))
}

#[tauri::command]
pub fn saved_sums(state: State<AppState>) -> CmdResult<Vec<geeknet_core::convsum::SavedSum>> {
    state.store(|s| s.saved_sums())
}

#[tauri::command]
pub fn save_sum(state: State<AppState>, id: Option<String>, name: String, conversations: Vec<String>) -> CmdResult<geeknet_core::convsum::SavedSum> {
    state.store(|s| s.save_sum(id.as_deref(), &name, &conversations))
}

#[tauri::command]
pub fn delete_sum(state: State<AppState>, id: String) -> CmdResult<()> {
    state.store(|s| s.delete_sum(&id))
}

#[tauri::command]
pub fn rename_conversation(state: State<AppState>, id: String, title: Option<String>) -> CmdResult<()> {
    state.store(|s| s.rename_conversation(&id, title.as_deref(), ACTOR))
}

#[tauri::command]
pub fn rename_session(state: State<AppState>, provider: Option<String>, session_id: String, title: Option<String>) -> CmdResult<()> {
    state.store(|s| s.rename_session(provider.as_deref(), &session_id, title.as_deref(), ACTOR))
}

#[tauri::command]
pub fn link_conversation(state: State<AppState>, provider: Option<String>, from: String, into: Option<String>) -> CmdResult<()> {
    state.store(|s| s.link_conversation(provider.as_deref(), &from, into.as_deref(), ACTOR))
}

#[tauri::command]
pub fn set_project_alias(state: State<AppState>, folder: String, name: Option<String>) -> CmdResult<()> {
    state.store(|s| s.set_project_alias(&folder, name.as_deref(), ACTOR))
}

#[tauri::command]
pub fn assign_conversation(state: State<AppState>, id: String, project_id: Option<i64>, work_item_id: Option<i64>) -> CmdResult<()> {
    state.store(|s| s.assign_conversation(&id, project_id, work_item_id, ACTOR))
}

// ------------------------------------------------------------------ project summary

#[tauri::command]
pub async fn project_costs(app: AppHandle, scope: ProjectScope) -> CmdResult<ProjectCosts> {
    in_background(app, move |s| s.project_costs(&scope)).await
}

#[tauri::command]
pub fn project_rules(state: State<AppState>, project_id: i64) -> CmdResult<ProjectRules> {
    state.store(|s| s.project_rules(project_id))
}

#[tauri::command]
pub fn save_project_rules(state: State<AppState>, project_id: i64, rules: ProjectRules) -> CmdResult<ProjectRules> {
    state.store(|s| s.save_project_rules(project_id, &rules, ACTOR))
}

/// Conversations into the sum of the chosen projects, or out of it.
#[tauri::command]
pub fn choose_project_conversations(state: State<AppState>, project_ids: Vec<i64>, ids: Vec<String>, on: bool) -> CmdResult<()> {
    state.store(|s| s.choose_project_conversations(&project_ids, &ids, on, ACTOR))
}

#[tauri::command]
pub fn project_view(state: State<AppState>) -> CmdResult<ProjectView> {
    state.store(|s| s.project_view())
}

#[tauri::command]
pub fn save_project_view(state: State<AppState>, view: ProjectView) -> CmdResult<()> {
    state.store(|s| s.save_project_view(&view))
}

/// The summary as the screen shows it, in the Downloads folder. Returns the path.
#[tauri::command]
pub fn export_project_csv(app: AppHandle, headers: Vec<String>, rows: Vec<Vec<String>>) -> CmdResult<String> {
    let csv = geeknet_core::export::table_csv(&headers, &rows)?;
    let name = format!("GeekNet_Cashier_project_{}.csv", chrono::Local::now().format("%Y-%m-%d_%H%M%S"));
    let path = app.path().download_dir().map_err(err)?.join(name);
    std::fs::write(&path, csv).map_err(err)?;
    Ok(path.to_string_lossy().into_owned())
}

/// Open a conversation at its provider. Only https links on the provider's own sites are opened.
#[tauri::command]
pub fn open_safe_url(url: String) -> CmdResult<()> {
    if !geeknet_core::subs::safe_open_url(&url) {
        return Err("קישור זה אינו נתמך לפתיחה".into());
    }
    shell_open(&url)
}

/// Jump back into a timer's conversation. The link is built here from the stored session (never
/// taken from the page) and checked again before Windows opens it.
#[tauri::command]
pub fn open_conv_timer_link(state: State<AppState>, id: i64) -> CmdResult<()> {
    let link = state.store(|s| Ok(s.get_conv_timer(id)?.and_then(|t| t.open_link)))?;
    match link {
        Some(l) if geeknet_core::subs::safe_conversation_link(&l) => shell_open(&l),
        _ => Err("אין קישור לשיחה הזו".into()),
    }
}

/// Double-click / right-click on a conversation anywhere in the app: jump to that conversation's
/// window. The page sends only the provider and session id; the link is built and checked here.
/// Returns `true` when the conversation itself was opened, `false` when only the provider's app or
/// site could be opened (no official link to that conversation), or a sentence saying why the
/// conversation itself could not be opened (the app or site was opened instead).
#[tauri::command]
pub async fn open_conversation(state: State<'_, AppState>, provider: String, session_id: Option<String>, channel: Option<String>) -> CmdResult<Value> {
    let link = state.store(|s| s.conversation_open_link(&provider, session_id.as_deref(), channel.as_deref()))?;
    match link {
        Ok((l, exact)) => {
            // Claude Code session inside the Claude desktop app: there is no link to it, but
            // Claude Code documents `claude --desktop --resume <id>`. Try that first; only when
            // it does not confirm, open the app's "new session" view as before and say why.
            let mut note = None;
            if !exact && l == "claude://code/new" {
                if let Some(sid) = session_id.filter(|s| resume_id_ok(s)) {
                    let configured: Option<String> = None;
                    match tauri::async_runtime::spawn_blocking(move || resume_in_claude_desktop(&sid, configured.as_deref())).await {
                        Ok(Ok(())) => return Ok(Value::Bool(true)),
                        Ok(Err(why)) => note = Some(why),
                        Err(_) => {}
                    }
                }
            }
            shell_open(&l)?;
            Ok(note.map(Value::String).unwrap_or(Value::Bool(exact)))
        }
        Err(why) => Err(why.into()),
    }
}

/// A session id we are willing to pass to a program: letters, digits and `-` only.
fn resume_id_ok(sid: &str) -> bool {
    (8..=64).contains(&sid.len()) && !sid.starts_with('-') && sid.chars().all(|c| c.is_ascii_alphanumeric() || c == '-')
}

/// Did `claude --desktop --resume` say it handed the session to the desktop app?
#[cfg(any(not(windows), test))]
fn resume_confirmed(stdout: &str) -> bool {
    stdout.contains("Opening session")
}

/// First Claude Code release that documents `claude --desktop --resume`.
const RESUME_MIN: (u32, u32, u32) = (2, 1, 285);

/// "2.1.290 (Claude Code)" → (2, 1, 290).
fn parse_version(out: &str) -> Option<(u32, u32, u32)> {
    let tok = out.split_whitespace().find(|t| t.chars().next().is_some_and(|c| c.is_ascii_digit()))?;
    let mut it = tok.split('.').map(|p| p.chars().take_while(|c| c.is_ascii_digit()).collect::<String>().parse::<u32>().ok());
    Some((it.next()??, it.next()??, it.next()??))
}

/// Why the same conversation was not opened, for the user.
fn resume_failure_text(version: Option<(u32, u32, u32)>) -> String {
    const TAIL: &str = "נפתח מסך שיחה חדשה ב-Claude; בחר שם את השיחה ברשימה.";
    match version {
        Some(v) if v < RESUME_MIN => format!("Claude Code במחשב הזה בגרסה {}.{}.{}, ופתיחת אותה שיחה דורשת 2.1.285 ומעלה (עדכן את Claude). {TAIL}", v.0, v.1, v.2),
        Some(v) => format!("Claude Code ({}.{}.{}) לא אישר את פתיחת השיחה, ייתכן שהיא עדיין פעילה באפליקציה. {TAIL}", v.0, v.1, v.2),
        None => format!("Claude Code לא אישר את פתיחת השיחה. {TAIL}"),
    }
}

/// Run the documented `claude --desktop --resume <session id>` from the session's own folder.
/// `Ok` only when Claude Code prints its confirmation line; otherwise the reason for the user.
fn resume_in_claude_desktop(sid: &str, configured: Option<&str>) -> Result<(), String> {
    use geeknet_collector::claude_transcripts;
    use std::time::Duration;
    let exe = crate::claude_usage::find_claude(configured).ok_or_else(|| "Claude Code לא נמצא במחשב הזה, אז נפתח מסך שיחה חדשה ב-Claude; בחר שם את השיחה ברשימה.".to_string())?;
    let cwd = claude_transcripts::find_session_file_anywhere(sid)
        .and_then(|f| claude_transcripts::build_handoff(&f).ok())
        .and_then(|h| h.cwd)
        .map(std::path::PathBuf::from)
        .filter(|p| p.is_dir())
        .unwrap_or_else(std::env::temp_dir);
    // Claude Code refuses `--desktop` when its output is redirected ("can't run non-interactively",
    // seen on a PC 2026-12-21), so on Windows it gets its own minimised console and we go by the
    // exit code.
    #[cfg(windows)]
    let (opened, said) = (run_in_console(&exe, &["--desktop", "--resume", sid], &cwd, Duration::from_secs(20)) == Some(0), String::new());
    #[cfg(not(windows))]
    let (opened, said) = {
        let said = run_both(&exe, &["--desktop", "--resume", sid], &cwd, Duration::from_secs(20));
        (resume_confirmed(&said), said)
    };
    if opened {
        return Ok(());
    }
    let version = crate::claude_usage::run_capture(&exe, &["--version"], &cwd, Duration::from_secs(10)).ok().and_then(|o| parse_version(&o));
    let mut why = resume_failure_text(version);
    // Claude Code's own answer helps the user (and us) see what is missing. One line, redacted.
    if let Some(line) = said.lines().map(str::trim).find(|l| !l.is_empty()) {
        let line: String = geeknet_core::redact::redact(line).chars().take(160).collect();
        why.push_str(&format!(" (תשובת Claude Code: {line})"));
    }
    Err(why)
}

/// Run a program in its own minimised console window (so it sees a real terminal) and return its
/// exit code, or `None` when it could not start, the path is not safe for `cmd`, or it did not
/// finish in time.
#[cfg(windows)]
fn run_in_console(exe: &std::path::Path, args: &[&str], cwd: &std::path::Path, timeout: std::time::Duration) -> Option<i32> {
    use std::os::windows::process::CommandExt;
    let exe_s = exe.to_string_lossy();
    let bad = |s: &str| s.chars().any(|c| matches!(c, '"' | '%' | '^' | '&' | '|' | '<' | '>' | '\n' | '\r' | '!'));
    if bad(&exe_s) || args.iter().any(|a| bad(a) || a.contains(' ')) {
        return None;
    }
    let mut c = std::process::Command::new("cmd");
    c.raw_arg(format!("/c start \"GeekNet_Cashier\" /min /wait \"{exe_s}\""));
    for a in args {
        c.raw_arg(a);
    }
    let mut child = c.current_dir(cwd).creation_flags(0x0800_0000).spawn().ok()?;
    let start = std::time::Instant::now();
    loop {
        match child.try_wait() {
            Ok(Some(status)) => return status.code(),
            Ok(None) if start.elapsed() > timeout => {
                let _ = child.kill();
                return None;
            }
            Ok(None) => std::thread::sleep(std::time::Duration::from_millis(50)),
            Err(_) => return None,
        }
    }
}

/// Run a program directly (no shell, no window) and return what it printed on stdout and stderr.
/// Killed after `timeout`; an error to start it gives an empty answer.
#[cfg(not(windows))]
fn run_both(exe: &std::path::Path, args: &[&str], cwd: &std::path::Path, timeout: std::time::Duration) -> String {
    use std::io::Read;
    use std::process::{Command, Stdio};
    let mut c = Command::new(exe);
    c.args(args).current_dir(cwd).stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        c.creation_flags(0x0800_0000); // CREATE_NO_WINDOW
    }
    let Ok(mut child) = c.spawn() else { return String::new() };
    let read = |r: Option<Box<dyn Read + Send>>| {
        std::thread::spawn(move || {
            let mut b = Vec::new();
            if let Some(r) = r {
                let _ = r.take(64 * 1024).read_to_end(&mut b);
            }
            String::from_utf8_lossy(&b).into_owned()
        })
    };
    let out = read(child.stdout.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let errs = read(child.stderr.take().map(|r| Box::new(r) as Box<dyn Read + Send>));
    let start = std::time::Instant::now();
    while matches!(child.try_wait(), Ok(None)) {
        if start.elapsed() > timeout {
            let _ = child.kill();
            let _ = child.wait();
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(50));
    }
    format!("{}\n{}", out.join().unwrap_or_default(), errs.join().unwrap_or_default())
}

pub(crate) fn shell_open(url: &str) -> CmdResult<()> {
    #[cfg(windows)]
    {
        use std::os::windows::process::CommandExt;
        std::process::Command::new("rundll32").args(["url.dll,FileProtocolHandler", url]).creation_flags(0x0800_0000).spawn().map_err(err)?;
    }
    #[cfg(not(windows))]
    {
        std::process::Command::new("xdg-open").arg(url).spawn().map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn get_titles_from_content(state: State<AppState>) -> CmdResult<bool> {
    state.store(|s| Ok(s.get_setting("titles_from_content")?.as_deref() != Some("off")))
}

#[tauri::command]
pub fn set_titles_from_content(state: State<AppState>, on: bool) -> CmdResult<()> {
    state.store(|s| {
        s.set_setting("titles_from_content", if on { "on" } else { "off" })?;
        s.audit(ACTOR, "titles_from_content", if on { "on" } else { "off" }, "ok", None)
    })
}

// ------------------------------------------------------------------ clients / projects / items

#[tauri::command]
pub fn biz_overview(state: State<AppState>, include_archived: bool) -> CmdResult<Value> {
    state.store(|s| {
        let clients = s.list_clients(include_archived)?;
        let projects = s.list_projects(None, include_archived)?;
        let mut progress = serde_json::Map::new();
        for p in &projects {
            progress.insert(p.id.to_string(), s.project_progress(p.id)?);
        }
        let contracts = s.list_contracts(None)?;
        let mut balances = serde_json::Map::new();
        for c in &contracts {
            balances.insert(c.id.to_string(), serde_json::to_value(s.bank_balance(c.id, None)?)?);
        }
        Ok(json!({
            "clients": clients, "projects": projects, "progress": progress, "contracts": contracts, "balances": balances,
            "unmapped_folders": s.unmapped_folders()?,
        }))
    })
}

#[tauri::command]
pub fn add_client(state: State<AppState>, name: String, kind: String, contact: Option<String>, notes: Option<String>) -> CmdResult<i64> {
    state.store(|s| s.add_client(&name, &kind, contact.as_deref(), notes.as_deref()))
}

#[tauri::command]
pub fn update_client(state: State<AppState>, client: Client) -> CmdResult<()> {
    state.store(|s| s.update_client(&client))
}

#[tauri::command]
pub fn set_client_logo(state: State<AppState>, id: i64, data_url: Option<String>) -> CmdResult<()> {
    state.store(|s| s.set_client_logo(id, data_url.as_deref()))
}

#[tauri::command]
pub fn add_biz_project(state: State<AppState>, client_id: i64, name: String, kind: String) -> CmdResult<i64> {
    state.store(|s| s.add_project(client_id, &name, &kind))
}

#[tauri::command]
pub fn update_biz_project(state: State<AppState>, id: i64, name: String, kind: String, archived: bool) -> CmdResult<()> {
    state.store(|s| s.update_project(id, &name, &kind, archived))
}

#[tauri::command]
pub fn map_project(state: State<AppState>, project_id: i64, kind: String, value: String) -> CmdResult<()> {
    state.store(|s| s.map_project(project_id, &kind, &value, ACTOR))
}

#[tauri::command]
pub fn unmap_project(state: State<AppState>, kind: String, value: String) -> CmdResult<()> {
    state.store(|s| s.unmap_project(&kind, &value, ACTOR))
}

#[tauri::command]
pub fn list_work_items(state: State<AppState>, project_id: Option<i64>, client_id: Option<i64>) -> CmdResult<Value> {
    state.store(|s| {
        let items = s.list_work_items(project_id, client_id)?;
        let mut out = vec![];
        for w in items {
            let (worked, deducted, overage, pending) = s.work_item_minutes(w.id)?;
            let decision = s.billing_decisions(w.id, false)?.into_iter().next();
            out.push(json!({ "item": w, "minutes": { "worked": worked, "deducted": deducted, "overage": overage, "pending": pending, "undecided": s.work_item_undecided(w.id)? }, "decision": decision }));
        }
        Ok(Value::Array(out))
    })
}

#[tauri::command]
pub fn add_work_item(state: State<AppState>, item: WorkItem) -> CmdResult<i64> {
    state.store(|s| s.add_work_item(&item, ACTOR))
}

#[tauri::command]
pub fn update_work_item(state: State<AppState>, item: WorkItem) -> CmdResult<()> {
    state.store(|s| s.update_work_item(&item, ACTOR))
}

#[tauri::command]
pub fn transition_work_item(state: State<AppState>, id: i64, to: String, note: Option<String>, evidence: Option<String>, at: Option<String>) -> CmdResult<WorkItem> {
    state.store(|s| s.transition_work_item(id, &to, ACTOR, note.as_deref(), evidence.as_deref(), at.as_deref()))
}

#[tauri::command]
pub fn owner_approve_work_item(state: State<AppState>, id: i64, note: Option<String>) -> CmdResult<()> {
    state.store(|s| s.owner_approve_work_item(id, ACTOR, note.as_deref()))
}

#[tauri::command]
pub fn work_item_history(state: State<AppState>, id: i64) -> CmdResult<Value> {
    state.store(|s| Ok(json!({ "events": s.work_item_events(Some(id), None)?, "decisions": s.billing_decisions(id, true)? })))
}

#[tauri::command]
pub fn add_project_note(state: State<AppState>, project_id: i64, day: String, kind: String, text: String) -> CmdResult<i64> {
    state.store(|s| s.add_project_note(project_id, &day, &kind, &text, ACTOR))
}

#[tauri::command]
pub fn project_timeline(state: State<AppState>, project_id: i64, from: String, to: String) -> CmdResult<Value> {
    state.store(|s| Ok(json!({ "days": s.project_timeline(project_id, &from, &to)?, "progress": s.project_progress(project_id)? })))
}

// ------------------------------------------------------------------ time and hour bank

#[tauri::command]
pub fn set_time_entry_billable(state: State<AppState>, id: i64, billable: bool) -> CmdResult<()> {
    state.store(|s| s.set_time_entry_billable(id, billable, ACTOR))
}

#[tauri::command]
pub fn set_time_entry_item(state: State<AppState>, id: i64, work_item_id: i64) -> CmdResult<()> {
    state.store(|s| s.set_time_entry_item(id, work_item_id, ACTOR))
}

#[tauri::command]
pub fn list_time_entries(state: State<AppState>, project_id: Option<i64>, client_id: Option<i64>, from: Option<String>, to: Option<String>) -> CmdResult<Value> {
    state.store(|s| Ok(serde_json::to_value(s.list_time_entries(project_id, client_id, from.as_deref(), to.as_deref())?)?))
}

#[tauri::command]
pub fn timer_action(state: State<AppState>, action: String, id: Option<i64>, project_id: Option<i64>, work_item_id: Option<i64>, description: Option<String>) -> CmdResult<Value> {
    state.store(|s| {
        Ok(match action.as_str() {
            "start" => json!({ "id": s.start_timer(project_id.unwrap_or(0), work_item_id, ACTOR, description.as_deref())? }),
            "pause" => {
                s.pause_timer(id.unwrap_or(0))?;
                json!({})
            }
            "resume" => {
                s.resume_timer(id.unwrap_or(0))?;
                json!({})
            }
            "stop" => serde_json::to_value(s.stop_timer(id.unwrap_or(0))?)?,
            "void" => {
                s.void_time_entry(id.unwrap_or(0), ACTOR)?;
                json!({})
            }
            _ => return Err(geeknet_core::store::StoreError::Invalid("unknown timer action".into())),
        })
    })
}

// ------------------------------------------------------------------ automatic conversation timers

#[tauri::command]
pub fn conv_timers(state: State<AppState>) -> CmdResult<Value> {
    state.store(|s| {
        Ok(json!({
            "items": s.list_conv_timers(20)?,
            "enabled": s.conv_timers_enabled()?,
            "popup": s.get_setting(geeknet_core::convtimer::SETTING_POPUP)?.as_deref() != Some("0"),
            "idle_min": s.conv_timer_idle_min()?,
        }))
    })
}

#[tauri::command]
pub fn conv_timer_action(app: AppHandle, state: State<AppState>, action: String, id: i64, project_id: Option<i64>, work_item_id: Option<i64>) -> CmdResult<()> {
    state.store(|s| {
        match action.as_str() {
            "assign" => {
                s.assign_conv_timer(id, project_id.unwrap_or(0), work_item_id, ACTOR)?;
            }
            "stop" => {
                s.stop_conv_timer(id, ACTOR)?;
            }
            "dismiss" => s.dismiss_conv_timer(id, ACTOR)?,
            "anonymous" => s.anonymous_conv_timer(id, ACTOR)?,
            "billable" => s.set_conv_timer_billable(id, true, ACTOR)?,
            "not_billable" => s.set_conv_timer_billable(id, false, ACTOR)?,
            _ => return Err(geeknet_core::store::StoreError::Invalid("unknown action".into())),
        }
        Ok(())
    })?;
    let _ = app.emit("data-changed", ());
    Ok(())
}

/// How often the reminder repeats while a Fable conversation stays active.
const FABLE_REMIND_EVERY: std::time::Duration = std::time::Duration::from_secs(5 * 60);

/// Settings switch of the Fable alarm, kept in the database so the background loop can read it.
#[tauri::command]
pub fn set_fable_alarm(state: State<AppState>, on: bool, quiet: bool) -> CmdResult<()> {
    use geeknet_core::convtimer::{SETTING_FABLE_ALARM, SETTING_FABLE_QUIET};
    state.store(|s| {
        s.set_setting(SETTING_FABLE_ALARM, if on { "1" } else { "0" })?;
        s.set_setting(SETTING_FABLE_QUIET, if quiet { "1" } else { "0" })
    })
}

/// The Settings test button: lets the owner hear the reminder exactly as it will sound.
#[tauri::command]
pub fn play_fable_chime() {
    super::sound::play_chime();
}

/// Fable in the Claude desktop app's chat window, as last seen by the background loop (no new look).
#[tauri::command]
pub fn claude_app_fable() -> Option<super::claude_app_window::AppFable> {
    super::claude_app_window::current()
}

/// "Open" on the Fable reminder of a Claude-app chat: brings the Claude window to the front.
#[tauri::command]
pub fn claude_app_focus() -> bool {
    super::claude_app_window::focus()
}

/// Settings check button: what the app can see of the Claude app's window right now.
#[tauri::command]
pub async fn claude_app_probe() -> super::claude_app_window::Probe {
    tauri::async_runtime::spawn_blocking(super::claude_app_window::probe).await.unwrap_or_default()
}

#[tauri::command]
pub fn set_conv_timer_settings(state: State<AppState>, enabled: bool, popup: bool, idle_min: i64) -> CmdResult<()> {
    use geeknet_core::convtimer::{SETTING_ENABLED, SETTING_IDLE_MIN, SETTING_POPUP};
    if !(1..=240).contains(&idle_min) {
        return Err("זמן ההמתנה חייב להיות בין 1 ל־240 דקות".into());
    }
    state.store(|s| {
        s.set_setting(SETTING_ENABLED, if enabled { "1" } else { "0" })?;
        s.set_setting(SETTING_POPUP, if popup { "1" } else { "0" })?;
        s.set_setting(SETTING_IDLE_MIN, &idle_min.to_string())?;
        s.audit(ACTOR, "conv_timer_settings", "settings", "ok", Some(&format!("enabled={enabled} popup={popup} idle={idle_min}")))
    })
}

/// Open the timers pop-up by hand (e.g. from the hour bank page). `async`: see `open_mini_window`.
#[tauri::command]
pub async fn open_timers_window(app: AppHandle) -> CmdResult<()> {
    super::show_timers(&app).map_err(err)
}

#[tauri::command]
pub fn hide_timers_window(app: AppHandle) -> CmdResult<()> {
    if let Some(w) = app.get_webview_window("timers") {
        w.hide().map_err(err)?;
    }
    Ok(())
}

#[tauri::command]
pub fn add_manual_time(state: State<AppState>, project_id: i64, work_item_id: Option<i64>, work_date: String, minutes: i64, description: Option<String>) -> CmdResult<i64> {
    state.store(|s| s.add_manual_time(project_id, work_item_id, ACTOR, &work_date, minutes, description.as_deref()))
}

#[tauri::command]
pub fn approve_time_entry(state: State<AppState>, id: i64) -> CmdResult<Value> {
    state.store(|s| Ok(serde_json::to_value(s.approve_time_entry(id, ACTOR)?)?))
}

#[tauri::command]
pub fn correct_time_entry(state: State<AppState>, id: i64, minutes: i64, reason: String) -> CmdResult<i64> {
    state.store(|s| s.correct_time_entry(id, minutes, &reason, ACTOR))
}

#[tauri::command]
pub fn add_contract(state: State<AppState>, contract: Contract, purchased_minutes: i64) -> CmdResult<i64> {
    state.store(|s| s.add_contract(&contract, purchased_minutes, ACTOR))
}

#[tauri::command]
pub fn update_contract_rate(state: State<AppState>, id: i64, rate: Option<String>, currency: Option<String>) -> CmdResult<()> {
    state.store(|s| s.update_contract_rate(id, rate.as_deref(), currency.as_deref(), ACTOR))
}

#[tauri::command]
pub fn bank_entry(state: State<AppState>, contract_id: i64, kind: String, minutes: i64, note: String) -> CmdResult<i64> {
    state.store(|s| s.bank_entry(contract_id, &kind, minutes, &note, ACTOR))
}

#[tauri::command]
pub fn bank_ledger(state: State<AppState>, contract_id: i64) -> CmdResult<Value> {
    state.store(|s| Ok(json!({ "ledger": s.ledger(contract_id)?, "balance": s.bank_balance(contract_id, None)? })))
}

#[tauri::command]
#[allow(clippy::too_many_arguments)]
pub fn decide_billing(state: State<AppState>, work_item_id: i64, decision: String, billed_minutes: i64, waived_minutes: i64, bank_effect: String, reason: Option<String>) -> CmdResult<i64> {
    state.store(|s| s.decide_billing(work_item_id, &decision, billed_minutes, waived_minutes, &bank_effect, ACTOR, reason.as_deref()))
}

// ------------------------------------------------------------------ exchange rates

#[tauri::command]
pub fn fx_status(state: State<AppState>) -> CmdResult<Value> {
    state.store(|s| {
        Ok(json!({
            "latest": s.latest_rate()?,
            "today": s.rate_for(&chrono::Utc::now().with_timezone(&s.report_tz()?).date_naive().to_string())?,
            "recent": s.list_rates(30)?,
            "last_fetch": s.get_setting("fx_last_fetch")?,
            "last_error": s.get_setting("fx_last_error")?,
            "source_url": geeknet_core::fx::BOI_SOURCE_URL,
        }))
    })
}

pub async fn fetch_boi(state: &AppState) -> CmdResult<usize> {
    let client = reqwest::Client::builder().timeout(std::time::Duration::from_secs(20)).user_agent("GeekNet_Cashier").build().map_err(err)?;
    let res = client.get(geeknet_core::fx::BOI_SOURCE_URL).send().await;
    let text = match res {
        Ok(r) if r.status().is_success() => r.text().await.map_err(err)?,
        Ok(r) => {
            let e = format!("HTTP {}", r.status());
            state.store(|s| s.set_setting("fx_last_error", &e))?;
            return Err(e);
        }
        Err(e) => {
            let e = err(e);
            state.store(|s| s.set_setting("fx_last_error", &e))?;
            return Err(e);
        }
    };
    let rows = geeknet_core::fx::parse_boi_csv(&text);
    if rows.is_empty() {
        state.store(|s| s.set_setting("fx_last_error", "no valid rates in the answer"))?;
        return Err("לא התקבלו שערים תקינים מבנק ישראל".into());
    }
    let n = state.store(|s| s.store_official_rates(&rows))?;
    state.store(|s| s.set_setting("fx_last_error", ""))?;
    Ok(n)
}

#[tauri::command]
pub async fn fx_refresh(state: State<'_, AppState>) -> CmdResult<usize> {
    fetch_boi(&state).await
}

#[tauri::command]
pub fn fx_set_manual(state: State<AppState>, date: String, rate: String, note: String) -> CmdResult<()> {
    state.store(|s| s.set_manual_rate(&date, &rate, &note, ACTOR))
}

// ------------------------------------------------------------------ charts

#[tauri::command]
pub fn daily_series(state: State<AppState>, filter: SeriesFilter) -> CmdResult<Value> {
    state.store(|s| Ok(serde_json::to_value(s.daily_series(&filter)?)?))
}

#[tauri::command]
pub fn get_report_tz(state: State<AppState>) -> CmdResult<String> {
    state.store(|s| Ok(s.report_tz()?.name().to_string()))
}

#[tauri::command]
pub fn set_report_tz(state: State<AppState>, tz: String) -> CmdResult<()> {
    if tz.parse::<chrono_tz::Tz>().is_err() {
        return Err("אזור זמן לא מוכר".into());
    }
    state.store(|s| {
        s.set_setting("report_tz", &tz)?;
        s.audit(ACTOR, "report_tz", &tz, "ok", None)
    })
}

// ------------------------------------------------------------------ branding and reports

#[tauri::command]
pub fn get_branding(state: State<AppState>) -> CmdResult<Value> {
    state.store(|s| Ok(json!({ "branding": s.branding()?, "logo": s.brand_logo()? })))
}

#[tauri::command]
pub fn set_branding(state: State<AppState>, branding: Branding) -> CmdResult<()> {
    state.store(|s| s.set_branding(&branding, ACTOR))
}

#[tauri::command]
pub fn set_brand_logo(state: State<AppState>, data_url: Option<String>) -> CmdResult<()> {
    state.store(|s| s.set_brand_logo(data_url.as_deref(), ACTOR))
}

/// The document and what to look at before it is issued, from one reading.
#[tauri::command]
pub async fn preview_report(app: AppHandle, request: ReportRequest, kind: String) -> CmdResult<geeknet_core::report::ReportPreview> {
    in_background(app, move |s| s.preview_report(&request, &kind)).await
}

#[tauri::command]
pub async fn issue_report(app: AppHandle, request: ReportRequest, correct_number: Option<String>) -> CmdResult<Value> {
    in_background(app, move |s| {
        let (n, v) = s.issue_report(&request, ACTOR, correct_number.as_deref())?;
        Ok(json!({ "number": n, "version": v }))
    })
    .await
}

/// Before a report goes out: the hours in it against the hours approved today. With `id`: a report
/// that was issued; with `request`: one that would be issued now.
#[tauri::command]
pub async fn check_report_hours(app: AppHandle, id: Option<i64>, request: Option<ReportRequest>) -> CmdResult<geeknet_core::hourscheck::HoursCheck> {
    match (id, request) {
        (Some(id), _) => in_background(app, move |s| s.check_issued_report(id)).await,
        (None, Some(r)) => in_background(app, move |s| s.check_new_report(&r)).await,
        (None, None) => Err("לא נבחר דוח לבדיקה".into()),
    }
}

/// The same report with today's hours, as a new version of its number.
#[tauri::command]
pub async fn reissue_report(app: AppHandle, id: i64, cuts: Option<geeknet_core::logoplace::LogoCuts>) -> CmdResult<Value> {
    in_background(app, move |s| {
        let (n, v) = s.reissue_report(id, ACTOR, cuts.unwrap_or_default())?;
        Ok(json!({ "number": n, "version": v }))
    })
    .await
}

#[tauri::command]
pub fn list_reports(state: State<AppState>, client_id: Option<i64>) -> CmdResult<Value> {
    state.store(|s| Ok(serde_json::to_value(s.list_reports(client_id)?)?))
}

#[tauri::command]
pub fn report_html(state: State<AppState>, id: i64) -> CmdResult<String> {
    state.store(|s| Ok(s.report_html(id)?.0))
}

/// Print a stored report to PDF with the system's Edge/Chrome (headless, our own child process,
/// time-limited) into the app's reports folder. The report is never sent anywhere.
#[tauri::command]
pub async fn export_report_pdf(state: State<'_, AppState>, id: i64) -> CmdResult<String> {
    let dir = super::report_cmds::reports_dir(&state)?;
    let (html, row) = state.store(|s| Ok((s.report_html(id)?.0, s.get_report(id)?)))?;
    let stem = geeknet_core::reportshare::file_stem(&row);
    let html_path = dir.join(format!("{stem}.html"));
    let pdf_path = dir.join(format!("{stem}.pdf"));
    // an approval and a mail draft belong to the file that is replaced now
    state.store(|s| s.report_exported(id))?;
    let _ = std::fs::remove_file(dir.join(format!("{stem}.eml")));
    if pdf_path.exists() {
        std::fs::remove_file(&pdf_path).map_err(|_| "ה־PDF הקודם פתוח בתוכנה אחרת. סוגרים אותו ומנסים שוב.")?;
    }
    std::fs::write(&html_path, html).map_err(err)?;
    let (h2, p2) = (html_path.clone(), pdf_path.clone());
    tokio::task::spawn_blocking(move || crate::pdf::print_to_pdf(&h2, &p2)).await.map_err(err)??;
    let p = pdf_path.to_string_lossy().into_owned();
    state.store(|s| s.set_report_pdf(id, &p))?;
    Ok(p)
}

#[tauri::command]
pub fn open_reports_folder(state: State<AppState>) -> CmdResult<()> {
    let dir = super::report_cmds::reports_dir(&state)?;
    #[cfg(windows)]
    std::process::Command::new("explorer").arg(&dir).spawn().map_err(err)?;
    #[cfg(not(windows))]
    std::process::Command::new("xdg-open").arg(&dir).spawn().map_err(err)?;
    Ok(())
}

// ------------------------------------------------------------------ loop guard

#[tauri::command]
pub fn guard_alerts(state: State<AppState>, active_only: bool) -> CmdResult<Value> {
    state.store(|s| Ok(serde_json::to_value(s.guard_alerts(active_only, 50)?)?))
}

#[tauri::command]
pub fn guard_decide(app: AppHandle, state: State<AppState>, id: i64, decision: String, continue_minutes: Option<i64>) -> CmdResult<String> {
    let r = state.store(|s| s.guard_decide(id, &decision, continue_minutes, ACTOR))?;
    let _ = app.emit("data-changed", ());
    Ok(r)
}

#[tauri::command]
pub fn get_guard_config(state: State<AppState>, scope: Option<String>) -> CmdResult<GuardConfig> {
    state.store(|s| s.guard_config(&scope.into_iter().collect::<Vec<_>>()))
}

#[tauri::command]
pub fn set_guard_config(state: State<AppState>, scope: String, config: Option<GuardConfig>) -> CmdResult<()> {
    state.store(|s| s.set_guard_config(&scope, config.as_ref(), ACTOR))
}

/// Background loop (runs while the app runs, minimised or not): detect loops on owned runs, raise
/// alerts with a stored deadline, enforce expired deadlines and "stop now" decisions, heartbeat,
/// and refresh exchange rates every 6 hours. After sleep/restart an expired deadline is enforced.
pub fn spawn_background(app: AppHandle) {
    std::thread::Builder::new()
        .name("geeknet-guard".into())
        .spawn(move || {
            let mut last_fx = std::time::Instant::now() - std::time::Duration::from_secs(6 * 3600 - 20);
            let mut tick: u64 = 0;
            let mut fable_seen: std::collections::HashSet<String> = std::collections::HashSet::new();
            let mut fable_reminded = std::time::Instant::now();
            let mut app_fable: Option<String> = None;
            loop {
                tick += 1;
                std::thread::sleep(std::time::Duration::from_secs(2));
                let st = app.state::<AppState>();
                let mut changed = false;
                // 1. detect
                let owned: Vec<String> = st.runs.lock().map(|m| m.keys().cloned().collect()).unwrap_or_default();
                for run in owned {
                    let r = st.store(|s| {
                        let info = s.list_runs()?.into_iter().find(|r| r.id == run);
                        let Some(info) = info.filter(|i| i.state == "running") else { return Ok(None) };
                        let sub: Option<String> = s.run_alert_context(&run, 1)?.get("subscription_id").and_then(|v| v.as_str()).map(str::to_string);
                        let mut scopes = vec![];
                        if let Some(sid) = &sub {
                            scopes.push(format!("sub:{sid}"));
                        }
                        if let Some(p) = &info.project {
                            scopes.push(format!("project:{p}"));
                        }
                        let cfg = s.guard_config(&scopes)?;
                        let rules = geeknet_core::anomaly::LoopRules { burn_tokens: cfg.burn_tokens, ..Default::default() };
                        let facts = s.run_facts(&run, rules.window_secs)?;
                        let signals = geeknet_core::anomaly::detect_loop(&rules, chrono::Utc::now().timestamp(), &facts);
                        if signals.is_empty() {
                            return Ok(None);
                        }
                        let mut ctx = s.run_alert_context(&run, rules.window_secs)?;
                        ctx["signals"] = serde_json::to_value(&signals)?;
                        ctx["certainty"] = json!("suspected");
                        ctx["thresholds"] = json!({ "repeat": rules.repeat_threshold, "errors": rules.error_threshold, "burn_tokens": rules.burn_tokens, "window_secs": rules.window_secs });
                        ctx["expected_action"] = json!(if cfg.mode == "enforce" { "stop_run" } else { "notify_only" });
                        ctx["response_secs"] = json!(cfg.response_secs);
                        ctx["sound"] = json!(cfg.sound);
                        ctx["quiet"] = json!(geeknet_core::guard::in_quiet_hours(&cfg, chrono::Local::now().time()));
                        let reason = signals.iter().map(|s| s.rule.as_str()).collect::<Vec<_>>().join(",");
                        s.guard_raise(&run, sub.as_deref(), &reason, &ctx, &cfg)
                    });
                    if let Ok(Some(_)) = r {
                        changed = true;
                        let _ = super::show_main(&app);
                    }
                }
                // 2. deadlines + stop queue
                if let Ok(exp) = st.store(|s| s.guard_expire(chrono::Utc::now())) {
                    changed |= !exp.is_empty();
                }
                if let Ok(queue) = st.store(|s| s.guard_stop_queue()) {
                    for (id, run) in queue {
                        let timeout = st.store(|s| s.guard_config(&[])).map(|c| c.stop_timeout_secs).unwrap_or(10).clamp(1, 60) as u64;
                        let res = super::stop_one(&st, &run, timeout, "loop_guard");
                        let (ok, detail) = match &res {
                            Ok(l) => (true, format!("local stop: {l}; provider billing for requests already sent is not confirmed")),
                            Err(e) => (false, e.clone()),
                        };
                        let _ = st.store(|s| s.set_run_stop_info(&run, "loop_guard", None));
                        let _ = st.store(|s| s.guard_stop_result(id, ok, &detail));
                        changed = true;
                    }
                }
                // 2b. automatic conversation timers: end idle ones, pop up for new / ended-unassigned
                if let Ok(ended) = st.store(|s| s.sweep_conv_timers()) {
                    changed |= ended > 0;
                }
                if let Ok((news, popup)) = st.store(|s| Ok((s.take_conv_timer_news()?, s.get_setting(geeknet_core::convtimer::SETTING_POPUP)?.as_deref() != Some("0")))) {
                    if !news.started.is_empty() || !news.ended_unassigned.is_empty() {
                        changed = true;
                        if !news.started.is_empty() {
                            let _ = st.store(|s| s.sync_conversations());
                        }
                        if popup {
                            let _ = super::show_timers(&app);
                        }
                    }
                }
                // 2c. Fable alarm: a conversation that just became active on a Fable model opens the timer
                // pop-up from here, because the app's windows do not run their own checks while hidden.
                if let Ok((active, on, quiet)) = st.store(|s| {
                    use geeknet_core::convtimer::{SETTING_FABLE_ALARM, SETTING_FABLE_QUIET};
                    Ok((s.active_fable_sessions()?, s.get_setting(SETTING_FABLE_ALARM)?.as_deref() != Some("0"), s.get_setting(SETTING_FABLE_QUIET)?.as_deref() == Some("1")))
                }) {
                    // the Claude app's own chat window leaves no request rows: its model picker is looked at
                    // every ~10 s, and only while the switch is on (see claude_app_window.rs)
                    if on && tick.is_multiple_of(5) {
                        app_fable = super::claude_app_window::tick().map(|a| a.id);
                    } else if !on {
                        app_fable = None;
                    }
                    let mut active = active;
                    active.extend(app_fable.clone());
                    let fresh = active.iter().any(|id| !fable_seen.contains(id));
                    let any = !active.is_empty();
                    fable_seen = active.into_iter().collect();
                    if fresh && on {
                        changed = true;
                        fable_reminded = std::time::Instant::now();
                        let _ = super::show_timers(&app);
                        if !quiet {
                            super::sound::play_chime();
                        }
                    } else if any && on && fable_reminded.elapsed() >= FABLE_REMIND_EVERY {
                        // still active: a soft reminder every few minutes until the model is switched or the chat stops
                        fable_reminded = std::time::Instant::now();
                        let _ = super::show_timers(&app);
                        if !quiet {
                            super::sound::play_chime();
                        }
                        let _ = app.emit("fable-remind", ());
                    }
                }
                let _ = st.store(|s| s.set_setting("heartbeat_at", &chrono::Utc::now().to_rfc3339()));
                // conversations list follows new sessions (titles from the source, every ~30 s)
                if tick.is_multiple_of(15) {
                    let _ = st.store(|s| s.sync_conversations());
                    // hour banks that are running out: once for a bank and level, kept in the alerts list
                    for a in st.store(|s| s.scan_bank_alerts()).unwrap_or_default() {
                        changed = true;
                        let _ = super::notify_user(app.clone(), a.title, a.text);
                    }
                }
                if changed {
                    let _ = app.emit("data-changed", ());
                }
                // 3. exchange rates (official source; failures are shown, never turned into 0)
                if last_fx.elapsed() > std::time::Duration::from_secs(6 * 3600) {
                    last_fx = std::time::Instant::now();
                    let st2 = app.state::<AppState>();
                    let _ = tauri::async_runtime::block_on(fetch_boi(&st2));
                }
            }
        })
        .expect("spawn guard loop");
}

#[cfg(test)]
mod open_conversation_tests {
    use super::{parse_version, resume_confirmed, resume_failure_text, resume_id_ok};

    #[test]
    fn resume_takes_only_plain_session_ids() {
        assert!(resume_id_ok("0f3a9c1e-7b2d-4e5f-8a6b-1c2d3e4f5a6b"));
        assert!(!resume_id_ok("abc"));
        assert!(!resume_id_ok("--dangerously-skip-permissions"));
        assert!(!resume_id_ok("0f3a9c1e 7b2d"));
        assert!(!resume_id_ok("0f3a9c1e&calc"));
    }

    #[test]
    fn resume_counts_only_the_documented_confirmation() {
        assert!(resume_confirmed("Opening session 0f3a9c1e in Claude Desktop\n"));
        assert!(!resume_confirmed(""));
        assert!(!resume_confirmed("error: unknown option '--desktop'"));
    }

    #[test]
    fn old_claude_code_is_named_in_the_reason() {
        assert_eq!(parse_version("2.1.119 (Claude Code)\n"), Some((2, 1, 119)));
        assert_eq!(parse_version("nothing"), None);
        assert!(resume_failure_text(Some((2, 1, 119))).contains("2.1.119"));
        assert!(resume_failure_text(Some((2, 1, 119))).contains("2.1.285"));
        assert!(!resume_failure_text(Some((2, 1, 300))).contains("2.1.285"));
    }

    #[cfg(unix)]
    #[test]
    fn run_both_reads_stdout_and_stderr() {
        let said = super::run_both(std::path::Path::new("/bin/sh"), &["-c", "echo one; echo two 1>&2"], &std::env::temp_dir(), std::time::Duration::from_secs(5));
        assert!(said.contains("one") && said.contains("two"));
    }
}
