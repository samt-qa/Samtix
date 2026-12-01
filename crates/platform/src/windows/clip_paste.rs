//! Focus, caret position and synthetic paste for the Clipboard tool.

use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{HWND, POINT, RECT};
use ::windows::Win32::Graphics::Gdi::{
    ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromPoint,
};
use ::windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT,
    KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY, VK_CONTROL, VK_LWIN, VK_MENU, VK_RWIN, VK_SHIFT,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    GUITHREADINFO, GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId,
    IsWindow, SetForegroundWindow,
};

use crate::{Point, Rect, Result, WindowId};

/// Marks Samtix's synthetic key presses (`dwExtraInfo`).
const INJECTED: usize = 0x5A4D_5458; // "SMTX"
const VK_V: u16 = 0x56;
/// How long a paste waits for the user to let go of the shortcut keys.
const MODIFIER_WAIT: Duration = Duration::from_millis(2000);
const FOCUS_WAIT: Duration = Duration::from_millis(500);

fn down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: plain key state query.
    (unsafe { GetAsyncKeyState(i32::from(vk.0)) }) < 0
}

fn modifiers_down() -> bool {
    [VK_SHIFT, VK_CONTROL, VK_MENU, VK_LWIN, VK_RWIN]
        .into_iter()
        .any(down)
}

fn key(vk: u16, up: bool) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(vk),
                wScan: 0,
                dwFlags: if up {
                    KEYEVENTF_KEYUP
                } else {
                    KEYBD_EVENT_FLAGS(0)
                },
                time: 0,
                dwExtraInfo: INJECTED,
            },
        },
    }
}

fn send(inputs: &[INPUT]) {
    // SAFETY: a slice of fully initialised keyboard INPUT structs.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize != inputs.len() {
        tracing::warn!("SendInput sent {sent} of {} events", inputs.len());
    }
}

/// Press Ctrl+V for the focused window. When the user is holding Ctrl (the
/// paste stack re-sending their own Ctrl+V), only V is sent.
pub fn inject_ctrl_v() {
    if down(VK_CONTROL) {
        send(&[key(VK_V, false), key(VK_V, true)]);
    } else {
        send(&[
            key(VK_CONTROL.0, false),
            key(VK_V, false),
            key(VK_V, true),
            key(VK_CONTROL.0, true),
        ]);
    }
}

/// Press and release one key.
pub fn inject_key(vk: u32) {
    let vk = vk as u16;
    send(&[key(vk, false), key(vk, true)]);
}

/// Give focus back to `target` and paste there: waits (off the UI thread)
/// until the user has released the shortcut's modifier keys and the target
/// is in the foreground, then presses Ctrl+V.
pub fn paste_into(target: Option<WindowId>) -> Result<()> {
    let target = target.map(|w| w.0 as isize);
    if let Some(t) = target {
        let h = HWND(t as *mut _);
        // SAFETY: IsWindow accepts any value; SetForegroundWindow is allowed
        // because Samtix owns the foreground (the popup was just active).
        unsafe {
            if IsWindow(Some(h)).as_bool() {
                let _ = SetForegroundWindow(h);
            }
        }
    }
    std::thread::Builder::new()
        .name("samtix-paste".into())
        .spawn(move || {
            let start = Instant::now();
            while modifiers_down() && start.elapsed() < MODIFIER_WAIT {
                std::thread::sleep(Duration::from_millis(10));
            }
            if let Some(t) = target {
                let start = Instant::now();
                // SAFETY: plain query.
                while unsafe { GetForegroundWindow() }.0 as isize != t
                    && start.elapsed() < FOCUS_WAIT
                {
                    std::thread::sleep(Duration::from_millis(10));
                }
            }
            // Let the target finish activating (some apps restore their
            // focused control on activation).
            std::thread::sleep(Duration::from_millis(30));
            inject_ctrl_v();
        })?;
    Ok(())
}

/// Where the popup should open: the text caret of the focused app if it
/// exposes one, else the mouse cursor (physical screen pixels).
pub fn anchor_point() -> Point {
    // SAFETY: plain queries into locals; the GUITHREADINFO carries its size.
    unsafe {
        let fg = GetForegroundWindow();
        if !fg.is_invalid() {
            let tid = GetWindowThreadProcessId(fg, None);
            let mut info = GUITHREADINFO {
                cbSize: size_of::<GUITHREADINFO>() as u32,
                ..Default::default()
            };
            if GetGUIThreadInfo(tid, &mut info).is_ok() && !info.hwndCaret.is_invalid() {
                let r: RECT = info.rcCaret;
                let mut pt = POINT {
                    x: r.left,
                    y: r.bottom,
                };
                if (r.right > r.left || r.bottom > r.top)
                    && ClientToScreen(info.hwndCaret, &mut pt).as_bool()
                {
                    return Point { x: pt.x, y: pt.y };
                }
            }
        }
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        Point { x: pt.x, y: pt.y }
    }
}

/// Work area (screen minus taskbar) and DPI of the monitor at `pt`.
pub(crate) fn work_area_at(pt: Point) -> (Rect, u32) {
    // SAFETY: MonitorFromPoint with DEFAULTTONEAREST always returns a
    // monitor; the info struct carries its size as the API requires.
    unsafe {
        let mon = MonitorFromPoint(POINT { x: pt.x, y: pt.y }, MONITOR_DEFAULTTONEAREST);
        let mut info = MONITORINFO {
            cbSize: size_of::<MONITORINFO>() as u32,
            ..Default::default()
        };
        let rect = if GetMonitorInfoW(mon, &mut info).as_bool() {
            let r = info.rcWork;
            Rect {
                x: r.left,
                y: r.top,
                width: r.right - r.left,
                height: r.bottom - r.top,
            }
        } else {
            Rect {
                x: pt.x - 400,
                y: pt.y - 400,
                width: 800,
                height: 800,
            }
        };
        let (mut dx, mut dy) = (96u32, 96u32);
        let dpi = if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy).is_ok() {
            dx
        } else {
            96
        };
        (rect, dpi)
    }
}

/// Apps use the dark theme (Settings > Personalization > Colors).
pub fn system_dark() -> bool {
    super::color_picker::system_uses_dark_theme()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn anchor_is_on_some_monitor() {
        let p = anchor_point();
        let (work, dpi) = work_area_at(p);
        assert!(dpi >= 96);
        assert!(work.width > 0 && work.height > 0);
    }
}
