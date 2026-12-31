//! Read-only check of the Grok Build agent log parser on a real PC: prints totals only.
//! `cargo run -p geeknet-collector --example grok_log_check [path-to-daemon.log]`
use geeknet_collector::grok_daemon_log as g;
use std::collections::BTreeMap;

fn main() {
    let path = std::env::args().nth(1).map(std::path::PathBuf::from).or_else(|| g::daemon_dir().map(|d| d.join("daemon.log"))).expect("no home dir");
    let mut st = g::LogState::default();
    let obs = g::read_new(&path, "check", &mut st).expect("read log");
    let mut by: BTreeMap<String, (usize, u64, u64, u64)> = BTreeMap::new();
    for o in &obs {
        let e = by.entry(format!("{} | {}", o.session_id.as_deref().unwrap_or("?"), o.model_reported.as_deref().unwrap_or("?"))).or_default();
        e.0 += 1;
        e.1 += o.usage.input_total.unwrap_or(0);
        e.2 += o.usage.output_total.unwrap_or(0);
        e.3 += o.usage.cache_read.unwrap_or(0);
    }
    println!("calls={}", obs.len());
    let dir = path.parent().unwrap();
    for (k, (n, i, out, c)) in by {
        let sid = k.split(" | ").next().unwrap_or("");
        println!("{k} | title={:?} | calls={n} input={i} output={out} cache_read={c}", g::session_title(dir, sid));
    }
}
