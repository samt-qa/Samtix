//! Win32 side of [`crate::text_io`]: synthesized keystrokes (`SendInput`),
//! the selection through the clipboard, keyboard layouts (`ToUnicodeEx`) and
//! a popup menu at the cursor.
//!
//! Called from short-lived worker threads. The popup menu creates its own
//! hidden owner window on the calling thread and destroys it before
//! returning, so nothing outlives a call.

use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::SystemInformation::GetLocalTime;
use ::windows::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use ::windows::Win32::UI::Input::KeyboardAndMouse::{
    GetAsyncKeyState, GetKeyboardLayout, GetKeyboardLayoutList, HKL, INPUT, INPUT_0,
    INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP,
    KEYEVENTF_UNICODE, MAPVK_VK_TO_VSC, MAPVK_VSC_TO_VK, MapVirtualKeyExW, MapVirtualKeyW,
    SendInput, ToUnicodeEx, VIRTUAL_KEY, VK_C, VK_CONTROL, VK_HOME, VK_INSERT, VK_LCONTROL,
    VK_LSHIFT, VK_LWIN, VK_MENU, VK_RETURN, VK_RMENU, VK_RWIN, VK_SHIFT, VK_TAB, VK_V,
};
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyMenu, DestroyWindow, GUITHREADINFO, GetClassNameW,
    GetCursorPos, GetForegroundWindow, GetGUIThreadInfo, GetWindowThreadProcessId, IsWindow,
    PostMessageW, RegisterClassW, SetForegroundWindow, TPM_LAYOUTRTL, TPM_LEFTALIGN, TPM_NONOTIFY,
    TPM_RETURNCMD, TPM_RIGHTALIGN, TPM_RIGHTBUTTON, TPM_TOPALIGN, TrackPopupMenu, WINDOW_EX_STYLE,
    WM_INPUTLANGCHANGEREQUEST, WM_NULL, WNDCLASSW, WS_EX_TOOLWINDOW, WS_POPUP,
};
use ::windows::core::{PCWSTR, w};

use super::clipboard;
use super::event_loop::NativePlatform;
use super::os_err;
use crate::text_io::{KeyShift, KeyboardLayout, LayoutKey, LocalTime};
use crate::{Menu, MenuId, PlatformError, Result, WindowId};

pub use super::clipboard::ClipboardBackup;

/// Marks our own synthesized input (`dwExtraInfo`), "SAMT".
const INPUT_TAG: usize = 0x5341_4D54;
/// Inputs per `SendInput` call when typing long texts.
const TYPE_CHUNK: usize = 64;
const TYPE_PAUSE: Duration = Duration::from_millis(4);
const POLL: Duration = Duration::from_millis(10);
/// How long to keep trying to give the foreground back after a popup menu.
const FOCUS_TIMEOUT: Duration = Duration::from_millis(500);
/// Time an app gets to handle its re-activation before keys are sent.
const FOCUS_SETTLE: Duration = Duration::from_millis(50);
const POPUP_CLASS: PCWSTR = w!("SamtixPopupMenuHost");

fn hwnd(w: WindowId) -> HWND {
    HWND(w.0 as usize as *mut _)
}

fn window_id(h: HWND) -> WindowId {
    WindowId(h.0 as usize as u64)
}

// ---------------------------------------------------------------------------
// Keystrokes

pub(crate) fn key_input(vk: VIRTUAL_KEY, up: bool) -> INPUT {
    // SAFETY: MapVirtualKeyW is a pure table lookup.
    let scan = unsafe { MapVirtualKeyW(u32::from(vk.0), MAPVK_VK_TO_VSC) } as u16;
    let mut flags = KEYBD_EVENT_FLAGS(0);
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    // Navigation keys live on the extended part of the keyboard.
    if matches!(vk, VK_HOME | VK_INSERT | VK_RMENU) {
        flags |= KEYEVENTF_EXTENDEDKEY;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: vk,
                wScan: scan,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INPUT_TAG,
            },
        },
    }
}

fn unicode_input(unit: u16, up: bool) -> INPUT {
    let mut flags = KEYEVENTF_UNICODE;
    if up {
        flags |= KEYEVENTF_KEYUP;
    }
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT {
                wVk: VIRTUAL_KEY(0),
                wScan: unit,
                dwFlags: flags,
                time: 0,
                dwExtraInfo: INPUT_TAG,
            },
        },
    }
}

pub(crate) fn send(inputs: &[INPUT]) -> Result<()> {
    if inputs.is_empty() {
        return Ok(());
    }
    // SAFETY: `inputs` is a valid slice of fully initialised INPUT structs
    // and the size argument is the size of one element, as required.
    let sent = unsafe { SendInput(inputs, size_of::<INPUT>() as i32) };
    if sent as usize == inputs.len() {
        Ok(())
    } else {
        // Typically UIPI: the target runs elevated and Samtix does not.
        Err(PlatformError::Os(format!(
            "SendInput delivered {sent} of {} events",
            inputs.len()
        )))
    }
}

/// Press `mods`, tap `key`, release `mods`.
fn chord(mods: &[VIRTUAL_KEY], key: VIRTUAL_KEY) -> Result<()> {
    let mut inputs: Vec<INPUT> = mods.iter().map(|&m| key_input(m, false)).collect();
    inputs.push(key_input(key, false));
    inputs.push(key_input(key, true));
    inputs.extend(mods.iter().rev().map(|&m| key_input(m, true)));
    send(&inputs)
}

fn is_down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: plain query of the global key state.
    (unsafe { GetAsyncKeyState(i32::from(vk.0)) } as u16 & 0x8000) != 0
}

const MODIFIERS: [VIRTUAL_KEY; 5] = [VK_LWIN, VK_RWIN, VK_SHIFT, VK_CONTROL, VK_MENU];

/// Wait until the user lets go of Win, Shift, Ctrl and Alt, so the keys we
/// send are not combined with the hotkey's modifiers (Ctrl+C would become
/// Win+Ctrl+C). After `timeout` the held modifiers are released by
/// synthesized key-ups; `false` tells that this happened.
pub fn wait_for_modifiers_released(timeout: Duration) -> bool {
    let start = Instant::now();
    loop {
        if !MODIFIERS.iter().any(|&m| is_down(m)) {
            return true;
        }
        if start.elapsed() >= timeout {
            break;
        }
        std::thread::sleep(POLL);
    }
    // A key tap first, so a released Win key does not open the Start menu.
    let mut inputs = vec![
        key_input(VIRTUAL_KEY(0xE8), false),
        key_input(VIRTUAL_KEY(0xE8), true),
    ];
    inputs.extend(
        MODIFIERS
            .iter()
            .filter(|&&m| is_down(m))
            .map(|&m| key_input(m, true)),
    );
    if let Err(e) = send(&inputs) {
        tracing::debug!("cannot release modifiers: {e}");
    }
    false
}

// ---------------------------------------------------------------------------
// Windows and focus

pub fn foreground_window() -> Option<WindowId> {
    // SAFETY: plain query.
    let h = unsafe { GetForegroundWindow() };
    (!h.is_invalid()).then(|| window_id(h))
}

/// Bring `w` back to the front (after our popup menu took the focus).
pub fn focus_window(w: WindowId) -> bool {
    let h = hwnd(w);
    // SAFETY: IsWindow accepts any value; SetForegroundWindow on a valid
    // window either succeeds or is refused by the foreground lock.
    unsafe { IsWindow(Some(h)).as_bool() && SetForegroundWindow(h).as_bool() }
}

/// Make `h` the foreground window even though another process owns the
/// foreground, by briefly attaching to the foreground thread's input queue.
pub(crate) fn force_foreground(h: HWND) -> bool {
    // SAFETY: attaching and detaching input queues of two live threads is
    // allowed; we always detach again. `h` is our own window.
    unsafe {
        if SetForegroundWindow(h).as_bool() {
            return true;
        }
        let fg = GetForegroundWindow();
        let fg_thread = GetWindowThreadProcessId(fg, None);
        let me = GetCurrentThreadId();
        if fg_thread == 0 || fg_thread == me {
            return false;
        }
        let attached = AttachThreadInput(me, fg_thread, true).as_bool();
        let mut ok = SetForegroundWindow(h).as_bool();
        if !ok {
            // The foreground lock lets the process that sent the last input
            // take the foreground: tap a key that has no meaning (VK 0xE8 is
            // unassigned) and try once more.
            let dummy = VIRTUAL_KEY(0xE8);
            if send(&[key_input(dummy, false), key_input(dummy, true)]).is_ok() {
                ok = SetForegroundWindow(h).as_bool();
            }
        }
        if attached {
            let _ = AttachThreadInput(me, fg_thread, false);
        }
        ok
    }
}

/// Thread that owns keyboard focus in the foreground window (the focused
/// child can live in another thread than the top-level window).
fn focus_thread() -> Option<(HWND, u32)> {
    // SAFETY: plain queries; GUITHREADINFO has its size set as required.
    unsafe {
        let fg = GetForegroundWindow();
        if fg.is_invalid() {
            return None;
        }
        let thread = GetWindowThreadProcessId(fg, None);
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        if GetGUIThreadInfo(thread, &mut info).is_ok() && !info.hwndFocus.is_invalid() {
            let t = GetWindowThreadProcessId(info.hwndFocus, None);
            if t != 0 {
                return Some((fg, t));
            }
        }
        Some((fg, thread))
    }
}

fn class_name(h: HWND) -> String {
    let mut buf = [0u16; 128];
    // SAFETY: the buffer is valid for its full length.
    let n = unsafe { GetClassNameW(h, &mut buf) };
    String::from_utf16_lossy(&buf[..n.max(0) as usize])
}

/// Terminals treat Ctrl+C as "interrupt"; they copy and paste with
/// Ctrl+Insert / Shift+Insert instead.
fn is_terminal(class: &str) -> bool {
    matches!(
        class,
        "ConsoleWindowClass"
            | "CASCADIA_HOSTING_WINDOW_CLASS"
            | "mintty"
            | "PuTTY"
            | "VirtualConsoleClass"
    )
}

fn foreground_is_terminal() -> bool {
    // SAFETY: plain query.
    let fg = unsafe { GetForegroundWindow() };
    !fg.is_invalid() && is_terminal(&class_name(fg))
}

// ---------------------------------------------------------------------------
// Selection and text

/// Copy the selection of the focused app and return it. `None` when the
/// app did not copy anything within `timeout` (nothing selected) or the
/// copied data has no text. The clipboard is changed: save it first with
/// [`ClipboardBackup::save`].
pub fn copy_selection(timeout: Duration) -> Result<Option<String>> {
    let before = clipboard::sequence_number();
    if foreground_is_terminal() {
        chord(&[VK_CONTROL], VK_INSERT)?;
    } else {
        chord(&[VK_CONTROL], VK_C)?;
    }
    let start = Instant::now();
    while start.elapsed() < timeout {
        std::thread::sleep(POLL);
        if clipboard::sequence_number() != before {
            // The owner may still be writing; give it a moment.
            std::thread::sleep(POLL);
            return clipboard::get_text();
        }
    }
    Ok(None)
}

/// Paste `text` into the focused app through the clipboard. Returns the
/// clipboard sequence number of our temporary content, for
/// [`ClipboardBackup::restore`].
pub fn paste_text(text: &str) -> Result<u32> {
    let seq = clipboard::set_text_transient(text)?;
    if foreground_is_terminal() {
        chord(&[VK_SHIFT], VK_INSERT)?;
    } else {
        chord(&[VK_CONTROL], VK_V)?;
    }
    Ok(seq)
}

/// Type `text` into the focused app as Unicode keystrokes. Line breaks are
/// sent as Enter and tabs as Tab.
pub fn type_text(text: &str) -> Result<()> {
    let mut inputs = Vec::with_capacity(text.len() * 2);
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        match c {
            '\r' | '\n' => {
                if c == '\r' && chars.peek() == Some(&'\n') {
                    chars.next();
                }
                inputs.push(key_input(VK_RETURN, false));
                inputs.push(key_input(VK_RETURN, true));
            }
            '\t' => {
                inputs.push(key_input(VK_TAB, false));
                inputs.push(key_input(VK_TAB, true));
            }
            _ => {
                let mut units = [0u16; 2];
                // Surrogate pairs: both halves, each pressed and released.
                for &u in c.encode_utf16(&mut units).iter() {
                    inputs.push(unicode_input(u, false));
                    inputs.push(unicode_input(u, true));
                }
            }
        }
    }
    for (i, chunk) in inputs.chunks(TYPE_CHUNK).enumerate() {
        if i > 0 {
            std::thread::sleep(TYPE_PAUSE);
        }
        send(chunk)?;
    }
    Ok(())
}

/// Shift+Home: select from the caret back to the start of the line.
pub fn select_to_line_start() -> Result<()> {
    chord(&[VK_SHIFT], VK_HOME)
}

// ---------------------------------------------------------------------------
// Popup menu

extern "system" fn popup_wndproc(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> ::windows::Win32::Foundation::LRESULT {
    // SAFETY: forwarding every message with its original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// Destroys the popup's owner window when dropped.
struct OwnerWindow(HWND);

impl Drop for OwnerWindow {
    fn drop(&mut self) {
        // SAFETY: created on this thread by `popup_menu`.
        let _ = unsafe { DestroyWindow(self.0) };
    }
}

/// Make `h` the foreground window again and wait until it is, so keys sent
/// next (a paste) reach it. The app restores its own focused control when it
/// is activated.
fn give_back_focus(h: HWND) {
    let start = Instant::now();
    loop {
        // SAFETY: plain queries.
        let (alive, fg) = unsafe { (IsWindow(Some(h)).as_bool(), GetForegroundWindow()) };
        if !alive {
            return;
        }
        if fg == h {
            // Let the app process WM_ACTIVATE / WM_SETFOCUS first.
            std::thread::sleep(FOCUS_SETTLE);
            return;
        }
        if start.elapsed() >= FOCUS_TIMEOUT {
            tracing::debug!("could not give the focus back");
            return;
        }
        force_foreground(h);
        std::thread::sleep(POLL);
    }
}

/// Show `menu` at the mouse cursor and return the chosen item (`None` when
/// dismissed). The window that had the focus gets it back before this
/// returns, so a paste goes to the right place.
pub fn popup_menu(menu: &Menu, rtl: bool) -> Option<MenuId> {
    let previous = foreground_window();
    let hmenu = match NativePlatform::build_menu(&menu.items) {
        Ok(m) => m,
        Err(e) => {
            tracing::error!("cannot build popup menu: {e}");
            return None;
        }
    };
    // SAFETY: the class uses a valid window procedure; the owner window is
    // destroyed by `OwnerWindow`, the menu by DestroyMenu below, both on this
    // thread. SetForegroundWindow + WM_NULL is the documented way to make
    // the menu close when the user clicks elsewhere.
    let cmd = unsafe {
        let owner = GetModuleHandleW(None).ok().and_then(|instance| {
            let class = WNDCLASSW {
                lpfnWndProc: Some(popup_wndproc),
                hInstance: instance.into(),
                lpszClassName: POPUP_CLASS,
                ..Default::default()
            };
            // Fails harmlessly when the class is already registered.
            RegisterClassW(&class);
            CreateWindowExW(
                WINDOW_EX_STYLE(WS_EX_TOOLWINDOW.0),
                POPUP_CLASS,
                w!("Samtix"),
                WS_POPUP,
                0,
                0,
                0,
                0,
                None,
                None,
                Some(instance.into()),
                None,
            )
            .ok()
        });
        let Some(owner) = owner.map(OwnerWindow) else {
            let _ = DestroyMenu(hmenu);
            return None;
        };
        let mut pt = POINT::default();
        let _ = GetCursorPos(&mut pt);
        if !force_foreground(owner.0) {
            tracing::debug!("popup menu could not take the foreground");
        }
        let mut flags = TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON | TPM_TOPALIGN;
        flags |= if rtl {
            TPM_LAYOUTRTL | TPM_RIGHTALIGN
        } else {
            TPM_LEFTALIGN
        };
        let cmd = TrackPopupMenu(hmenu, flags, pt.x, pt.y, None, owner.0, None);
        let _ = PostMessageW(Some(owner.0), WM_NULL, WPARAM(0), LPARAM(0));
        let _ = DestroyMenu(hmenu);
        cmd.0
    };
    if let Some(w) = previous {
        give_back_focus(hwnd(w));
    }
    (cmd > 0).then_some(MenuId(cmd as u32))
}

// ---------------------------------------------------------------------------
// Keyboard layouts

/// Scan codes of the typing keys: number row, three letter rows, the ISO
/// key next to left Shift, and Space.
const SCAN_CODES: &[u16] = &[
    0x29, 0x02, 0x03, 0x04, 0x05, 0x06, 0x07, 0x08, 0x09, 0x0A, 0x0B, 0x0C, 0x0D, //
    0x10, 0x11, 0x12, 0x13, 0x14, 0x15, 0x16, 0x17, 0x18, 0x19, 0x1A, 0x1B, 0x2B, //
    0x1E, 0x1F, 0x20, 0x21, 0x22, 0x23, 0x24, 0x25, 0x26, 0x27, 0x28, //
    0x56, 0x2C, 0x2D, 0x2E, 0x2F, 0x30, 0x31, 0x32, 0x33, 0x34, 0x35, //
    0x39,
];

/// `ToUnicodeEx` flag: do not change the keyboard state (no dead-key
/// leftovers). Windows 10 1607+.
const TU_NO_STATE_CHANGE: u32 = 0x4;

fn key_state(shift: KeyShift) -> [u8; 256] {
    let mut ks = [0u8; 256];
    if matches!(shift, KeyShift::Shift | KeyShift::ShiftAltGr) {
        ks[usize::from(VK_SHIFT.0)] = 0x80;
        ks[usize::from(VK_LSHIFT.0)] = 0x80;
    }
    if matches!(shift, KeyShift::AltGr | KeyShift::ShiftAltGr) {
        for vk in [VK_CONTROL, VK_LCONTROL, VK_MENU, VK_RMENU] {
            ks[usize::from(vk.0)] = 0x80;
        }
    }
    ks
}

fn layout_keys(hkl: HKL) -> Vec<LayoutKey> {
    let mut keys = Vec::new();
    let mut buf = [0u16; 8];
    for &scan in SCAN_CODES {
        // SAFETY: pure table lookup for a layout handle from the system.
        let vk = unsafe { MapVirtualKeyExW(u32::from(scan), MAPVK_VSC_TO_VK, Some(hkl)) };
        if vk == 0 {
            continue;
        }
        for shift in [
            KeyShift::None,
            KeyShift::Shift,
            KeyShift::AltGr,
            KeyShift::ShiftAltGr,
        ] {
            let ks = key_state(shift);
            // SAFETY: valid key-state array and output buffer; the flag keeps
            // the thread's keyboard state untouched.
            let n = unsafe {
                ToUnicodeEx(
                    vk,
                    u32::from(scan),
                    &ks,
                    &mut buf,
                    TU_NO_STATE_CHANGE,
                    Some(hkl),
                )
            };
            // n < 0: dead key (accent that waits for the next key), skipped.
            if n > 0 {
                let len = (n as usize).min(buf.len());
                keys.push(LayoutKey {
                    scan,
                    shift,
                    text: String::from_utf16_lossy(&buf[..len]),
                });
            }
        }
    }
    keys
}

fn hkl_id(h: HKL) -> u64 {
    h.0 as usize as u64
}

/// The installed keyboard layouts, in the order of the language bar.
pub fn installed_layouts() -> Vec<KeyboardLayout> {
    // SAFETY: the first call asks for the count, the second fills a buffer
    // of exactly that size.
    let list = unsafe {
        let n = GetKeyboardLayoutList(None);
        if n <= 0 {
            return Vec::new();
        }
        let mut list = vec![HKL::default(); n as usize];
        let got = GetKeyboardLayoutList(Some(&mut list));
        list.truncate(got.max(0) as usize);
        list
    };
    list.into_iter()
        .map(|h| KeyboardLayout {
            id: hkl_id(h),
            keys: layout_keys(h),
        })
        .collect()
}

/// Keyboard layout of the focused window.
pub fn foreground_layout() -> Option<u64> {
    let (_, thread) = focus_thread()?;
    // SAFETY: plain query for a thread id.
    let h = unsafe { GetKeyboardLayout(thread) };
    (!h.0.is_null()).then(|| hkl_id(h))
}

/// Ask window `w` to switch its input language to `layout`.
pub fn switch_layout(w: WindowId, layout: u64) -> Result<()> {
    // SAFETY: posting a documented message; a stale window just fails.
    unsafe {
        PostMessageW(
            Some(hwnd(w)),
            WM_INPUTLANGCHANGEREQUEST,
            WPARAM(0),
            LPARAM(layout as usize as isize),
        )
    }
    .map_err(os_err)
}

pub fn local_time() -> LocalTime {
    // SAFETY: plain query.
    let t = unsafe { GetLocalTime() };
    LocalTime {
        year: i32::from(t.wYear),
        month: t.wMonth as u8,
        day: t.wDay as u8,
        hour: t.wHour as u8,
        minute: t.wMinute as u8,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn terminals_are_recognised() {
        assert!(is_terminal("ConsoleWindowClass"));
        assert!(is_terminal("CASCADIA_HOSTING_WINDOW_CLASS"));
        assert!(!is_terminal("Notepad"));
    }

    #[test]
    fn layouts_are_readable() {
        // Every Windows machine has at least one layout with letters on it.
        let layouts = installed_layouts();
        assert!(!layouts.is_empty());
        assert!(layouts.iter().all(|l| l.keys.len() > 40), "{layouts:?}");
        let t = local_time();
        assert!(t.year >= 2024 && (1..=12).contains(&t.month));
    }

    /// Print what every key of every installed layout types:
    /// `cargo test -p samtix-platform -- --ignored --nocapture dump_layouts`.
    #[test]
    #[ignore = "diagnostic output"]
    fn dump_layouts() {
        println!("foreground: {:x?}", foreground_layout());
        for l in installed_layouts() {
            println!("layout {:08x}", l.id);
            for k in l.keys {
                println!("  {:02x} {:?} {:?}", k.scan, k.shift, k.text);
            }
        }
    }
}
