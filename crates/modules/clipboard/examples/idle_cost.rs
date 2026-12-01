//! Measurement harness for docs/benchmarks.md: a runner-like process (the
//! platform event loop) with the Clipboard tool off or on, using a throwaway
//! config folder. It registers the tool's real default hotkeys, so it also
//! shows whether they are free on this machine.
//!
//! ```powershell
//! cargo run --release -p samtix-module-clipboard --example idle_cost -- off
//! cargo run --release -p samtix-module-clipboard --example idle_cost -- on
//! cargo run --release -p samtix-module-clipboard --example idle_cost -- popup
//! ```
//! `on`/`off` keep running for idle sampling (`Get-Process`); stop with Ctrl+C.
//! `popup` opens the history popup over 200 seeded items five times and
//! prints the time to the first painted frame, then exits.

use std::time::{Duration, Instant};

use samtix_clipboard_core::history::Content;
use samtix_core::module::{Module, ModuleContext};
use samtix_module_clipboard::Clipboard;
use samtix_platform::{EventLoop, Flow, HotkeyId, Hotkeys, NativePlatform};

fn main() {
    let mode = std::env::args().nth(1).unwrap_or_else(|| "on".into());
    let dir = std::env::temp_dir().join(format!("samtix-clipboard-bench-{}", std::process::id()));
    let mut platform = match NativePlatform::new() {
        Ok(p) => p,
        Err(e) => {
            eprintln!("platform: {e}");
            return;
        }
    };
    let mut module = Clipboard::new();
    let settings = module.default_settings();
    let bindings = module.hotkeys(&settings);
    if mode != "off" {
        let ctx = ModuleContext {
            config_dir: dir.clone(),
            language: "ar".into(),
        };
        if let Err(e) = module.enable(&ctx, &settings) {
            eprintln!("enable: {e}");
            return;
        }
        for (i, b) in bindings.iter().enumerate() {
            let r = platform.register_hotkey(HotkeyId(100 + i as u32), &b.hotkey);
            println!(
                "hotkey {} ({}) -> {:?}",
                b.hotkey,
                b.action,
                r.map(|()| "registered")
            );
        }
    }
    println!("pid {} mode {mode}", std::process::id());

    if mode == "popup" {
        let items = (0..200)
            .map(|i| {
                if i % 3 == 0 {
                    Content::text(format!("نص تجريبي رقم {i} من Samtix للبحث"))
                } else {
                    Content::text(format!(
                        "Samtix benchmark item {i} lorem ipsum dolor sit amet"
                    ))
                }
            })
            .collect();
        module.seed_history(items);
        for run in 0..5 {
            let t = Instant::now();
            if let Err(e) = module.on_hotkey("popup") {
                eprintln!("popup: {e}");
            }
            println!(
                "popup run {run}: {:.1} ms",
                t.elapsed().as_secs_f64() * 1000.0
            );
            samtix_platform::clipboard_tool::close_popup();
            samtix_platform::clipboard_tool::pump_messages(Duration::from_millis(150));
        }
        let _ = module.disable();
        let _ = std::fs::remove_dir_all(&dir);
        return;
    }

    let _ = platform.run(&mut |_, _event| Flow::Continue);
    let _ = module.disable();
    let _ = std::fs::remove_dir_all(&dir);
}
