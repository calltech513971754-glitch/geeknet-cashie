//! Chrome Native Messaging host for the GeekNet_Cashier extension.
//! Chrome starts it with the caller origin as the first argument; we only accept
//! chrome-extension:// origins (the registered manifest further restricts the exact ID).
//! It forwards a minimal browser observation to the loopback collector using the token
//! stored in the OS credential store. The extension bundle itself holds no secret.

use geeknet_collector::native::{handle_message, read_frame, write_frame};
use std::io::{stdin, stdout};

fn main() {
    let origin = std::env::args().nth(1).unwrap_or_default();
    if !origin.starts_with("chrome-extension://") {
        eprintln!("refusing unknown caller");
        std::process::exit(2);
    }
    let token = keyring::Entry::new("GeekNet_Cashier", "collector-token").and_then(|e| e.get_password()).ok();
    let machine = std::env::var("COMPUTERNAME").or_else(|_| std::env::var("HOSTNAME")).unwrap_or_else(|_| "this-pc".into());
    let mut input = stdin().lock();
    let mut output = stdout().lock();
    while let Ok(Some(msg)) = read_frame(&mut input) {
        let reply = handle_message(&msg, token.as_deref(), &machine, geeknet_collector::DEFAULT_PORT);
        if write_frame(&mut output, &reply).is_err() {
            break;
        }
    }
}
