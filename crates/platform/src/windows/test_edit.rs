//! A small window with a multi-line edit box, owned by this process, for the
//! `#[ignore]` live tests of the Text Tools and Snippets modules. Tests type
//! into it instead of into the user's own applications.

use std::sync::mpsc;
use std::time::{Duration, Instant};

use ::windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use ::windows::Win32::System::LibraryLoader::GetModuleHandleW;
use ::windows::Win32::System::Threading::GetCurrentThreadId;
use ::windows::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use ::windows::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DestroyWindow, DispatchMessageW, ES_AUTOVSCROLL, ES_MULTILINE,
    GUITHREADINFO, GW_CHILD, GetForegroundWindow, GetGUIThreadInfo, GetMessageW, GetWindow, MSG,
    PostQuitMessage, PostThreadMessageW, RegisterClassW, SW_SHOW, SendMessageW, ShowWindow,
    TranslateMessage, WINDOW_EX_STYLE, WINDOW_STYLE, WM_APP, WM_DESTROY, WM_GETTEXT,
    WM_GETTEXTLENGTH, WM_SETFOCUS, WM_SETTEXT, WNDCLASSW, WS_CHILD, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};
use ::windows::core::{PCWSTR, w};

use ::windows::Win32::UI::Input::KeyboardAndMouse::VIRTUAL_KEY;

use super::text_io::{force_foreground, key_input, send};
use super::wide;

const CLASS: PCWSTR = w!("SamtixTestEditWindow");
const EM_SETSEL: u32 = 0xB1;
const MSG_FOCUS: u32 = WM_APP + 7;
const MSG_CLOSE: u32 = WM_APP + 8;

extern "system" fn wndproc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_DESTROY {
        // SAFETY: ends this thread's message loop.
        unsafe { PostQuitMessage(0) };
        return LRESULT(0);
    }
    if msg == WM_SETFOCUS {
        // Like a real editor: when the window is activated again (for
        // example after a popup menu closed), the edit box gets the focus.
        // SAFETY: `hwnd` is our live top-level window; its only child is
        // the edit box.
        unsafe {
            if let Ok(edit) = GetWindow(hwnd, GW_CHILD) {
                let _ = SetFocus(Some(edit));
            }
        }
        return LRESULT(0);
    }
    // SAFETY: forwarding with the original arguments.
    unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }
}

/// The test window. Closed when dropped.
#[derive(Debug)]
pub struct TestEditWindow {
    top: isize,
    edit: isize,
    thread: u32,
}

impl TestEditWindow {
    /// Open the window (on its own UI thread) with `text` in the edit box.
    pub fn open(text: &str) -> Option<Self> {
        let (tx, rx) = mpsc::channel();
        std::thread::spawn(move || {
            // SAFETY: plain window creation on this thread, which then runs
            // the message loop that serves both windows until WM_DESTROY.
            unsafe {
                let Ok(instance) = GetModuleHandleW(None) else {
                    return;
                };
                let class = WNDCLASSW {
                    lpfnWndProc: Some(wndproc),
                    hInstance: instance.into(),
                    lpszClassName: CLASS,
                    ..Default::default()
                };
                RegisterClassW(&class);
                let Ok(top) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    CLASS,
                    w!("Samtix text test"),
                    WS_OVERLAPPEDWINDOW | WS_VISIBLE,
                    200,
                    200,
                    700,
                    300,
                    None,
                    None,
                    Some(instance.into()),
                    None,
                ) else {
                    return;
                };
                let Ok(edit) = CreateWindowExW(
                    WINDOW_EX_STYLE(0),
                    w!("EDIT"),
                    PCWSTR::null(),
                    WS_CHILD | WS_VISIBLE | WINDOW_STYLE((ES_MULTILINE | ES_AUTOVSCROLL) as u32),
                    10,
                    10,
                    660,
                    230,
                    Some(top),
                    None,
                    Some(instance.into()),
                    None,
                ) else {
                    let _ = DestroyWindow(top);
                    return;
                };
                let _ = ShowWindow(top, SW_SHOW);
                let _ = tx.send((top.0 as isize, edit.0 as isize, GetCurrentThreadId()));
                let mut msg = MSG::default();
                while GetMessageW(&mut msg, None, 0, 0).as_bool() {
                    match msg.message {
                        MSG_FOCUS => {
                            let _ = SetFocus(Some(edit));
                        }
                        MSG_CLOSE => {
                            let _ = DestroyWindow(top);
                        }
                        _ => {
                            let _ = TranslateMessage(&msg);
                            DispatchMessageW(&msg);
                        }
                    }
                }
            }
        });
        let (top, edit, thread) = rx.recv_timeout(Duration::from_secs(5)).ok()?;
        let w = Self { top, edit, thread };
        w.set_text(text);
        Some(w)
    }

    fn top(&self) -> HWND {
        HWND(self.top as *mut _)
    }

    fn edit(&self) -> HWND {
        HWND(self.edit as *mut _)
    }

    pub fn set_text(&self, text: &str) {
        let wide = wide(text);
        // SAFETY: the buffer is NUL-terminated and outlives the synchronous call.
        unsafe {
            SendMessageW(
                self.edit(),
                WM_SETTEXT,
                Some(WPARAM(0)),
                Some(LPARAM(wide.as_ptr() as isize)),
            );
        }
    }

    pub fn text(&self) -> String {
        // SAFETY: the buffer has room for the reported length plus the NUL.
        unsafe {
            let len = SendMessageW(self.edit(), WM_GETTEXTLENGTH, None, None)
                .0
                .max(0) as usize;
            let mut buf = vec![0u16; len + 1];
            let n = SendMessageW(
                self.edit(),
                WM_GETTEXT,
                Some(WPARAM(buf.len())),
                Some(LPARAM(buf.as_mut_ptr() as isize)),
            )
            .0
            .max(0) as usize;
            String::from_utf16_lossy(&buf[..n.min(len)])
        }
    }

    /// Select the whole text (`end = None`) or put the caret at `start`.
    pub fn select(&self, start: usize, end: Option<usize>) {
        let end = end.map_or(-1isize, |e| e as isize);
        // SAFETY: plain control message.
        unsafe {
            SendMessageW(
                self.edit(),
                EM_SETSEL,
                Some(WPARAM(start)),
                Some(LPARAM(end)),
            );
        }
    }

    /// Bring the window to the front with the keyboard focus in the edit
    /// box. `true` once it is the foreground window.
    pub fn activate(&self) -> bool {
        let start = Instant::now();
        while start.elapsed() < Duration::from_secs(3) {
            force_foreground(self.top());
            // SAFETY: posting to our own UI thread.
            unsafe {
                let _ = PostThreadMessageW(self.thread, MSG_FOCUS, WPARAM(0), LPARAM(0));
            }
            std::thread::sleep(Duration::from_millis(150));
            if self.is_foreground() {
                return true;
            }
        }
        false
    }

    /// Press and release the virtual key `vk` (for example `0x31` = `1` to
    /// pick the first item of an open menu).
    pub fn press_key(vk: u16) -> crate::Result<()> {
        let vk = VIRTUAL_KEY(vk);
        send(&[key_input(vk, false), key_input(vk, true)])
    }

    /// In front, with the keyboard focus in the edit box.
    pub fn is_foreground(&self) -> bool {
        let mut info = GUITHREADINFO {
            cbSize: size_of::<GUITHREADINFO>() as u32,
            ..Default::default()
        };
        // SAFETY: plain queries; the struct size is set as required.
        unsafe {
            GetForegroundWindow() == self.top()
                && GetGUIThreadInfo(self.thread, &mut info).is_ok()
                && info.hwndFocus == self.edit()
        }
    }
}

impl Drop for TestEditWindow {
    fn drop(&mut self) {
        // SAFETY: posting to our own UI thread, which destroys the window.
        unsafe {
            let _ = PostThreadMessageW(self.thread, MSG_CLOSE, WPARAM(0), LPARAM(0));
        }
    }
}
