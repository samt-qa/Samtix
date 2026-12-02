//! Samtix utility windows (Tauri 2 + React + TypeScript): Disk space map,
//! Port Inspector, Timers, System Info and the performance bar.
//!
//! Started on demand by the runner (shortcut or tray entry) as
//! `samtix-utilities --page <disk-map|ports|timers|system-info|perf-bar>`
//! (`--close` closes that page's window), and by the Explorer
//! entry as `samtix-utilities --page disk-map "<folder>"`. One process holds
//! every open utility window; later launches are forwarded to it (single
//! instance) and open or focus their page. The process exits when its last
//! window closes, so nothing stays in memory while the tools are unused.
#![cfg_attr(not(test), windows_subsystem = "windows")]

mod common;
mod diskmap;
mod perfbar;
mod ports;
mod scan;
mod sysinfo;
mod timers;

use std::time::Duration;

use anyhow::Context;
use samtix_module_utilities::{CLOSE_FLAG, Page};
use tauri::{
    AppHandle, Emitter, LogicalSize, Manager, PhysicalPosition, WebviewUrl, WebviewWindowBuilder,
    WindowEvent,
};

use crate::common::Config;
use crate::diskmap::DiskState;
use crate::perfbar::BarState;
use crate::timers::TimerState;

/// Marks the elevated copy started by "Run as administrator" in the Port
/// Inspector: it must not hand over to the (unelevated) instance it replaces.
pub const ELEVATED_RESTART: &str = "--elevated-restart";

/// What a command line asks for.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Request {
    page: Page,
    path: Option<String>,
    /// Close the page's window instead of opening it.
    close: bool,
}

fn parse_args(args: &[String]) -> Request {
    let mut page = None;
    let mut path = None;
    let mut close = false;
    let mut it = args.iter().skip(1);
    while let Some(a) = it.next() {
        match a.as_str() {
            "--page" => page = it.next().and_then(|p| Page::parse(p)),
            s if s == CLOSE_FLAG => close = true,
            s if s.starts_with("--") => {}
            s if !s.trim().is_empty() => path = Some(s.trim().to_owned()),
            _ => {}
        }
    }
    Request {
        // A bare folder (e.g. from an older menu entry) opens the map.
        page: page.unwrap_or(Page::DiskMap),
        path,
        close,
    }
}

fn html(page: Page) -> &'static str {
    match page {
        Page::DiskMap => "diskmap.html",
        Page::Ports => "ports.html",
        Page::Timers => "timers.html",
        Page::SystemInfo => "sysinfo.html",
        Page::PerfBar => "perfbar.html",
    }
}

/// Open `req.page`, or bring it forward when it is already open.
fn open(app: &AppHandle, req: Request) {
    let label = req.page.as_str();
    if req.close {
        match app.get_webview_window(label) {
            Some(w) => {
                let _ = w.close();
            }
            // Started only to close a window that is not open.
            None if app.webview_windows().is_empty() => app.exit(0),
            None => {}
        }
        return;
    }
    if let Some(w) = app.get_webview_window(label) {
        match req.page {
            // The bar's shortcut toggles it.
            Page::PerfBar => {
                let _ = w.close();
                return;
            }
            Page::Timers => timers::on_forward(app),
            Page::DiskMap => {
                if let Some(p) = req.path {
                    let _ = w.emit("dm-open-path", p);
                }
            }
            Page::Ports | Page::SystemInfo => {}
        }
        let _ = w.unminimize();
        let _ = w.show();
        let _ = w.set_focus();
        return;
    }
    if req.page == Page::DiskMap {
        *app.state::<DiskState>()
            .initial
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner) = req.path;
    }
    if let Err(e) = create(app, req.page) {
        tracing::error!("cannot open the {label} window: {e}");
    }
}

fn create(app: &AppHandle, page: Page) -> tauri::Result<()> {
    let label = page.as_str();
    let b = WebviewWindowBuilder::new(app, label, WebviewUrl::App(html(page).into()))
        .title("Samtix")
        .visible(false);
    let w = match page {
        Page::DiskMap => b
            .inner_size(1180.0, 760.0)
            .min_inner_size(820.0, 560.0)
            .center()
            .build()?,
        Page::Ports => b
            .inner_size(1100.0, 680.0)
            .min_inner_size(760.0, 460.0)
            .center()
            .build()?,
        Page::Timers => {
            let state = app.state::<TimerState>();
            let (width, height) = timers::NORMAL_SIZE;
            let b = b
                .inner_size(width, height)
                .resizable(false)
                .maximizable(false)
                .decorations(false)
                .shadow(true)
                .always_on_top(state.settings().always_on_top);
            let w = b.build()?;
            match state.position().filter(|p| on_screen(app, *p)) {
                Some((x, y)) => w.set_position(PhysicalPosition::new(x, y))?,
                None => w.center()?,
            }
            let handle = app.clone();
            w.on_window_event(move |e| {
                let st = handle.state::<TimerState>();
                match e {
                    WindowEvent::Moved(p) => st.set_position(p.x, p.y),
                    WindowEvent::Destroyed => st.save_position(),
                    _ => {}
                }
            });
            timers::spawn_ticker(app.clone());
            // Keep the logical size on high-DPI screens.
            w.set_size(LogicalSize::new(width, height))?;
            w
        }
        Page::SystemInfo => b
            .inner_size(940.0, 680.0)
            .min_inner_size(720.0, 500.0)
            .center()
            .build()?,
        Page::PerfBar => {
            let (width, height) = perfbar::INITIAL_SIZE;
            let w = b
                .inner_size(width, height)
                .resizable(false)
                .maximizable(false)
                .minimizable(false)
                .decorations(false)
                .transparent(true)
                .shadow(false)
                .skip_taskbar(true)
                .always_on_top(true)
                .focused(false)
                .build()?;
            let state = app.state::<BarState>();
            match state.position().filter(|p| on_screen(app, *p)) {
                Some((x, y)) => w.set_position(PhysicalPosition::new(x, y))?,
                None => top_center(&w)?,
            }
            let handle = app.clone();
            w.on_window_event(move |e| {
                let st = handle.state::<BarState>();
                match e {
                    WindowEvent::Moved(p) => st.set_position(p.x, p.y),
                    WindowEvent::Destroyed => st.save_position(&handle.state::<Config>().dir),
                    _ => {}
                }
            });
            perfbar::spawn_sampler(app.clone());
            w
        }
    };
    // The window starts hidden and the UI shows it after the first themed
    // paint. Safety net if that never happens.
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(2000));
        if !w.is_visible().unwrap_or(true) {
            let _ = w.show();
        }
    });
    Ok(())
}

/// Near the top edge of the screen the cursor is on, centered.
fn top_center(w: &tauri::WebviewWindow) -> tauri::Result<()> {
    let Some(m) = w.current_monitor()?.or(w.primary_monitor()?) else {
        return Ok(());
    };
    let area = m.work_area();
    let size = w.outer_size()?;
    let x = area.position.x + (area.size.width as i32 - size.width as i32) / 2;
    let y = area.position.y + (12.0 * m.scale_factor()) as i32;
    w.set_position(PhysicalPosition::new(x, y))
}

/// Whether a saved window position is still on a connected monitor.
fn on_screen(app: &AppHandle, (x, y): (i32, i32)) -> bool {
    app.available_monitors()
        .map(|ms| {
            ms.iter().any(|m| {
                let p = m.position();
                let s = m.size();
                let (w, h) = (s.width as i32, s.height as i32);
                x + 40 >= p.x && x + 40 <= p.x + w && y + 10 >= p.y && y + 10 <= p.y + h
            })
        })
        .unwrap_or(false)
}

fn main() -> anyhow::Result<()> {
    let dir = samtix_platform::config_dir().context("no settings folder")?;
    let args: Vec<String> = std::env::args().collect();
    let first = parse_args(&args);
    let bar = BarState::load(&dir);
    let cfg = Config { dir };

    let mut builder = tauri::Builder::default();
    if !args.iter().any(|a| a == ELEVATED_RESTART) {
        // Must be the first plugin: a second launch hands over its request
        // and exits before anything else runs.
        builder = builder.plugin(tauri_plugin_single_instance::init(|app, argv, _cwd| {
            open(app, parse_args(&argv));
        }));
    }
    builder
        .plugin(tauri_plugin_dialog::init())
        .manage(TimerState::new(&cfg))
        .manage(cfg)
        .manage(DiskState::default())
        .manage(bar)
        .invoke_handler(tauri::generate_handler![
            show_window,
            diskmap::dm_startup,
            diskmap::dm_drives,
            diskmap::dm_scan,
            diskmap::dm_cancel,
            diskmap::dm_view,
            diskmap::dm_lists,
            diskmap::dm_reveal,
            diskmap::dm_recycle,
            ports::pi_startup,
            ports::pi_list,
            ports::pi_kill,
            ports::pi_restart_elevated,
            timers::tm_startup,
            timers::tm_command,
            timers::tm_snapshot,
            timers::tm_parse,
            timers::tm_set_compact,
            timers::tm_set_click_through,
            sysinfo::si_startup,
            sysinfo::si_collect,
            perfbar::pb_startup,
            perfbar::pb_resize,
        ])
        .setup(move |app| {
            open(app.handle(), first);
            Ok(())
        })
        .run(tauri::generate_context!())
        .context("utilities window failed")
}

/// Show the calling window once it has painted. The performance bar does
/// not take the focus from the app the user is in.
#[tauri::command]
fn show_window(window: tauri::WebviewWindow) {
    let _ = window.show();
    if window.label() != perfbar::LABEL {
        let _ = window.set_focus();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| (*s).to_owned()).collect()
    }

    #[test]
    fn args_pick_page_and_path() {
        assert_eq!(
            parse_args(&a(&["exe", "--page", "ports"])),
            Request {
                page: Page::Ports,
                path: None,
                close: false
            }
        );
        assert_eq!(
            parse_args(&a(&["exe", "--page", "disk-map", "D:\\Media"])),
            Request {
                page: Page::DiskMap,
                path: Some("D:\\Media".into()),
                close: false
            }
        );
        assert_eq!(
            parse_args(&a(&["exe", "--page", "timers", ELEVATED_RESTART])).page,
            Page::Timers
        );
        // Unknown page or none: the disk map.
        assert_eq!(parse_args(&a(&["exe", "--page", "x"])).page, Page::DiskMap);
        assert_eq!(parse_args(&a(&["exe"])).page, Page::DiskMap);
        assert_eq!(html(Page::Timers), "timers.html");
        let r = parse_args(&a(&["exe", "--page", "perf-bar", CLOSE_FLAG]));
        assert_eq!((r.page, r.close), (Page::PerfBar, true));
        assert_eq!(html(Page::SystemInfo), "sysinfo.html");
    }
}
