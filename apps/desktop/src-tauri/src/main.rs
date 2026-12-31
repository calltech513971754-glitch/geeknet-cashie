// Prevents an extra console window on Windows in release.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    // Chrome/Edge start the app as the browser extension's native messaging host with the caller
    // origin as the first argument: serve that and exit, without opening a window.
    if let Some(origin) = std::env::args().nth(1).filter(|a| a.starts_with("chrome-extension://")) {
        std::process::exit(geeknet_cashier_lib::native_host_main(&origin));
    }
    geeknet_cashier_lib::run()
}
