//! Alert sound: Windows' own `Alarm01.wav`, falling back to the
//! "notification" system sound.

use ::windows::Win32::Media::Audio::{
    PlaySoundW, SND_ALIAS, SND_ASYNC, SND_FILENAME, SND_NODEFAULT,
};
use ::windows::core::{HSTRING, w};

pub fn play_alert() {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| "C:\\Windows".into());
    let path = HSTRING::from(format!("{root}\\Media\\Alarm01.wav"));
    // SAFETY: the strings outlive the calls; SND_ASYNC copies what it needs.
    unsafe {
        if !PlaySoundW(&path, None, SND_FILENAME | SND_ASYNC | SND_NODEFAULT).as_bool() {
            let _ = PlaySoundW(w!("SystemNotification"), None, SND_ALIAS | SND_ASYNC);
        }
    }
}
