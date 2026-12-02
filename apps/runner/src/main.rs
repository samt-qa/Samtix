//! Samtix runner — the always-running, WebView-free process.
//!
//! Behaviour derived from PowerToys `src/runner/main.cpp`: single instance
//! (a second launch forwards to the first and exits), optional elevated
//! restart, module loading, tray icon, then the message loop.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod app;
mod cli;
mod logging;

use std::process::ExitCode;

use samtix_core::settings::SettingsStore;
use samtix_platform::{Event, EventLoop, NativePlatform, ipc};

fn main() -> ExitCode {
    match run() {
        Ok(()) => ExitCode::SUCCESS,
        Err(e) => {
            tracing::error!("fatal: {e:#}");
            ExitCode::FAILURE
        }
    }
}

fn run() -> anyhow::Result<()> {
    let raw_args: Vec<String> = std::env::args().skip(1).collect();
    let cli = cli::Cli::parse(&raw_args);

    let config_dir = samtix_platform::config_dir()?;
    let _log_guard = logging::init(&config_dir.join("logs"));
    tracing::info!(version = env!("CARGO_PKG_VERSION"), args = ?raw_args, "starting");

    if cli.uninstall {
        return uninstall();
    }

    let Some(instance) = samtix_platform::acquire_single_instance()? else {
        // Another runner owns this session: hand it our request and leave.
        let msg = cli.forward_message();
        tracing::info!(kind = msg.kind(), "runner already running; forwarding");
        if let Err(e) = ipc::send(&msg) {
            tracing::warn!("could not reach the running instance: {e}");
        }
        return Ok(());
    };
    if cli.forward_only() {
        tracing::info!("no runner was running; nothing to forward");
        return Ok(());
    }

    let store = SettingsStore::new(&config_dir);
    let (general, load_error) = match store.load_general() {
        Ok(g) => (g, None),
        Err(e) => {
            tracing::error!("general settings unreadable, using defaults: {e}");
            (Default::default(), Some(e))
        }
    };

    if general.run_elevated && !cli.no_elevate && !samtix_platform::is_elevated() {
        // Release the mutex first so the elevated copy can take it.
        drop(instance);
        let mut args = raw_args.clone();
        args.push("--no-elevate".into());
        match samtix_platform::relaunch_elevated(&args) {
            Ok(true) => return Ok(()),
            Ok(false) | Err(_) => {
                tracing::warn!("continuing without elevation");
                return run_with_instance(store, general, load_error, None);
            }
        }
    }
    run_with_instance(store, general, load_error, Some(instance))
}

/// Undo what Samtix registered for this user, for the uninstaller: stop the
/// running instance, then remove the autostart entry and the Explorer menu.
/// Settings files are left alone (the uninstaller asks about those).
fn uninstall() -> anyhow::Result<()> {
    use std::time::{Duration, Instant};

    if ipc::send(&samtix_core::ipc::IpcMessage::Quit).is_ok() {
        // Wait until the running instance has released the single-instance lock.
        let deadline = Instant::now() + Duration::from_secs(5);
        while Instant::now() < deadline {
            if samtix_platform::acquire_single_instance()?.is_some() {
                break;
            }
            std::thread::sleep(Duration::from_millis(100));
        }
    }
    let mut result = Ok(());
    if let Err(e) = samtix_platform::remove_autostart() {
        tracing::error!("uninstall: cannot remove autostart: {e}");
        result = Err(e.into());
    }
    // The Windows 11 menu package first: removing it also brings back the
    // classic verbs, which the next steps then delete.
    if let Err(e) = samtix_platform::shell_menu::modern_menu::remove() {
        tracing::error!("uninstall: cannot remove the Windows 11 menu: {e}");
        result = Err(e.into());
    }
    // Both entries: "Rename with Samtix" and "Create folders here…".
    let none = samtix_module_rename::context_menu::Wanted::NONE;
    if let Err(e) = samtix_module_rename::context_menu::apply(none, "en") {
        tracing::error!("uninstall: cannot remove the Explorer menu: {e}");
        result = Err(e.into());
    }
    if let Err(e) = samtix_module_utilities::context_menu::apply(false, "en") {
        tracing::error!("uninstall: cannot remove the disk map Explorer menu: {e}");
        result = Err(e.into());
    }
    tracing::info!("uninstall cleanup done");
    result
}

fn run_with_instance(
    store: SettingsStore,
    general: samtix_core::settings::GeneralSettings,
    load_error: Option<samtix_core::settings::SettingsError>,
    instance: Option<samtix_platform::InstanceGuard>,
) -> anyhow::Result<()> {
    // If we gave the mutex up for a declined elevation, take it back.
    let _instance = match instance {
        Some(i) => i,
        None => match samtix_platform::acquire_single_instance()? {
            Some(i) => i,
            None => return Ok(()),
        },
    };

    let mut platform = NativePlatform::new()?;

    let proxy = platform.proxy();
    let _ipc = ipc::serve(&ipc::endpoint_name(), move |msg| {
        if let Err(e) = proxy.send(Event::Ipc(msg)) {
            tracing::warn!("dropping ipc message: {e}");
        }
    })?;

    let mut app = app::App::new(store, general, app::builtin_modules());
    app.start(&mut platform);
    if let Some(e) = load_error {
        app.report_invalid_settings(&mut platform, &e);
    }
    platform.run(&mut |p, ev| app.handle(p, ev))?;
    app.shutdown(&mut platform);
    tracing::info!("exited cleanly");
    Ok(())
}
