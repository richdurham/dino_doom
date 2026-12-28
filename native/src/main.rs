#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

#[cfg(not(target_arch = "wasm32"))]
fn main() {
    let args: Vec<String> = std::env::args().collect();
    if args.iter().any(|a| a == "--headless-smoke") {
        if let Err(e) = rex_rumble::platform::run_headless_smoke() {
            eprintln!("headless smoke failed: {e}");
            std::process::exit(1);
        }
        println!("headless smoke ok");
        return;
    }

    if let Err(e) = rex_rumble::platform::run_app() {
        eprintln!("Rex Rumble error: {e}");
        std::process::exit(1);
    }
}

#[cfg(target_arch = "wasm32")]
fn main() {}
