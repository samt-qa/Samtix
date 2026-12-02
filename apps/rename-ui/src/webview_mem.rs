//! Keeps the WebView2 memory cost of a tool window down.
//!
//! Every window of this app is built with the same [`BROWSER_ARGS`] (WebView2
//! shares one browser process only between windows with identical arguments),
//! and [`trim_when_minimized`] asks WebView2 to drop caches while a window is
//! minimized (`MemoryUsageTargetLevel` = Low, restored to Normal when it comes
//! back).
//!
//! `--disable-gpu`: the pages are plain DOM/CSS (no WebGL, no canvas effects),
//! so software rendering looks the same, and the GPU process drops from about
//! 135 MB to about 18 MB of private memory. The first three items are Tauri's
//! own defaults, which setting the arguments would otherwise replace.

use tauri::{WebviewWindow, WindowEvent};

/// WebView2 browser arguments for every window of this app.
pub const BROWSER_ARGS: &str =
    "--disable-features=msWebOOUI,msPdfOOUI,msSmartScreenProtection --disable-gpu";

/// Lower WebView2's memory target while `w` is minimized.
pub fn trim_when_minimized(w: &WebviewWindow) {
    let handle = w.clone();
    w.on_window_event(move |e| {
        if let WindowEvent::Resized(_) = e {
            set_low(&handle, handle.is_minimized().unwrap_or(false));
        }
    });
}

#[cfg(not(windows))]
fn set_low(_w: &WebviewWindow, _low: bool) {}

#[cfg(windows)]
fn set_low(w: &WebviewWindow, low: bool) {
    use webview2_com::Microsoft::Web::WebView2::Win32::{
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW, COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL,
        ICoreWebView2_19,
    };
    use windows_core::Interface;
    let level = if low {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_LOW
    } else {
        COREWEBVIEW2_MEMORY_USAGE_TARGET_LEVEL_NORMAL
    };
    let _ = w.with_webview(move |pw| {
        // SAFETY: plain COM calls on the live controller, on the UI thread
        // (`with_webview` runs the closure there). Older runtimes without
        // ICoreWebView2_19 fail the cast and are left alone.
        let r = unsafe {
            pw.controller()
                .CoreWebView2()
                .and_then(|c| c.cast::<ICoreWebView2_19>())
                .and_then(|c| c.SetMemoryUsageTargetLevel(level))
        };
        if let Err(e) = r {
            tracing::debug!("memory target level: {e}");
        }
    });
}
