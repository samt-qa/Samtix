use serde_json::json;

use super::*;

fn state(settings: &Value) -> State {
    State {
        config: Config::from_settings(settings),
        dir: PathBuf::from("."),
        lang: "en".into(),
        history: History::new(),
        writer: None,
        stack: None,
        sync: None,
    }
}

#[test]
fn default_hotkeys_avoid_windows_and_samtix() {
    let m = Clipboard::new();
    let hk = m.hotkeys(&m.default_settings());
    let names: Vec<String> = hk.iter().map(|b| b.hotkey.to_string()).collect();
    assert_eq!(names, ["Win+Alt+V", "Win+Alt+C"]);
    assert_eq!(hk[0].action, ACTION_POPUP);
    assert_eq!(hk[1].action, ACTION_STACK);
    for taken in ["Win+V", "Win+Shift+V", "Win+Shift+C", "Win+Ctrl+T"] {
        assert!(!names.iter().any(|n| n == taken), "{taken}");
    }
}

#[test]
fn hotkeys_follow_the_switches() {
    let m = Clipboard::new();
    let none = m.hotkeys(&json!({"history_enabled": false, "stack_enabled": false}));
    assert!(none.is_empty());
    let only_stack = m.hotkeys(&json!({"history_enabled": false, "stack_hotkey": "nonsense"}));
    assert_eq!(only_stack.len(), 1);
    assert_eq!(
        only_stack[0].hotkey.to_string(),
        "Win+Alt+C",
        "invalid falls back"
    );
}

#[test]
fn defaults_are_private_by_default() {
    let c = Config::from_settings(&cfg::default_settings());
    assert!(c.history_enabled && c.stack_enabled);
    assert!(!c.persist, "history stays in memory unless asked");
    assert!(!c.sync_enabled && !c.sync_images && !c.sync_files);
    assert!(c.is_excluded(r"C:\Program Files\KeePassXC\KeePassXC.exe"));
}

#[test]
fn remember_respects_the_store_switches() {
    let mut s = state(&json!({"store_rich_text": false, "store_images": false}));
    let rich = Content::Text(samtix_clipboard_core::history::TextContent {
        text: "Samtix".into(),
        html: Some(b"<b>Samtix</b>".to_vec()),
        rtf: None,
    });
    s.remember(rich, Origin::Local);
    let Content::Text(t) = &s.history.entries()[0].content else {
        panic!("text");
    };
    assert!(t.html.is_none(), "rich text stripped");
    let img = capture::image_from_png(
        samtix_clipboard_core::image::encode_png(&samtix_clipboard_core::formats::Bgra {
            width: 1,
            height: 1,
            pixels: vec![1, 2, 3, 255],
        })
        .expect("png"),
        1 << 20,
    )
    .expect("img");
    s.remember(img, Origin::Local);
    assert_eq!(s.history.len(), 1, "images not stored");
    let mut off = state(&json!({"history_enabled": false}));
    off.remember(Content::text("x"), Origin::Local);
    assert!(off.history.is_empty());
}

#[test]
fn limits_and_listener_needs() {
    let mut s = state(&json!({"max_items": 2}));
    for t in ["a", "b", "c"] {
        s.remember(Content::text(t), Origin::Local);
    }
    assert_eq!(s.history.len(), 2);
    assert!(s.listening_needed());
    let mut quiet = state(&json!({"history_enabled": false, "sync_enabled": false}));
    assert!(!quiet.listening_needed(), "nothing watches the clipboard");
    quiet.stack = Some(PasteStack::new(quiet.config.stack_order));
    assert!(quiet.listening_needed(), "an active paste stack does");
    assert!(quiet.wanted().images && quiet.wanted().files);
}

#[test]
fn memory_only_history_has_a_smaller_cap() {
    let mem = Config::from_settings(&json!({"max_image_mb": 8}));
    assert!(!mem.persist);
    assert_eq!(limits(&mem).max_bytes, MAX_MEMORY_BYTES);
    let disk = Config::from_settings(&json!({"persist": true}));
    assert_eq!(limits(&disk).max_bytes, MAX_TOTAL_BYTES);
    // One picture of the largest allowed size always fits.
    let big = Config::from_settings(&json!({"max_image_mb": 32}));
    assert!(limits(&big).max_bytes > big.max_image_bytes());
    // Oldest items go first once the cap is reached.
    let mut s = state(&json!({"max_items": 500}));
    let chunk = "x".repeat(1 << 20);
    for i in 0..30 {
        s.remember(Content::text(format!("{i}{chunk}")), Origin::Local);
    }
    assert!(s.history.total_bytes() <= MAX_MEMORY_BYTES);
    assert!(s.history.len() < 30);
    let newest = s.history.entries().first().map(|e| e.content.clone());
    assert_eq!(newest, Some(Content::text(format!("29{chunk}"))));
}

#[test]
fn screen_skips_own_private_and_excluded_copies() {
    let config = Config::from_settings(&cfg::default_settings());
    let app = ClipMeta {
        owner_path: r"C:\Windows\notepad.exe".into(),
        has_text: true,
        ..Default::default()
    };
    assert_eq!(screen(&app, &config), Screen::Read);
    let ours = ClipMeta {
        ours: true,
        ..app.clone()
    };
    assert_eq!(screen(&ours, &config), Screen::Ours);
    // Our own private writes are still just ours.
    let ours_private = ClipMeta {
        exclude_monitor: true,
        ..ours
    };
    assert_eq!(screen(&ours_private, &config), Screen::Ours);
    for private in [
        ClipMeta {
            exclude_monitor: true,
            ..app.clone()
        },
        ClipMeta {
            no_history: true,
            ..app.clone()
        },
        ClipMeta {
            no_cloud: true,
            ..app.clone()
        },
    ] {
        assert_eq!(screen(&private, &config), Screen::Private);
    }
    let keepass = ClipMeta {
        owner_path: r"C:\Program Files\KeePassXC\KeePassXC.exe".into(),
        ..app.clone()
    };
    assert_eq!(screen(&keepass, &config), Screen::Excluded);
    // Private wins over excluded (no need to look at the app).
    let both = ClipMeta {
        no_cloud: true,
        ..keepass
    };
    assert_eq!(screen(&both, &config), Screen::Private);
    // An unknown owner is not excluded.
    let unknown = ClipMeta {
        owner_path: String::new(),
        ..app
    };
    assert_eq!(screen(&unknown, &config), Screen::Read);
}

#[test]
fn watcher_callback_is_sendable() {
    // The change callback runs on the watcher thread: what it captures
    // must be `Send`.
    fn assert_send<T: Send>(_: &T) {}
    let shared: Shared = Arc::new(Mutex::new(state(&cfg::default_settings())));
    let weak = Arc::downgrade(&shared);
    let cb: clip::ChangeFn = Box::new(move || {
        if let Some(shared) = weak.upgrade() {
            on_clipboard_change(&shared);
        }
    });
    assert_send(&cb);
}

#[test]
fn device_name_falls_back_to_the_computer_name() {
    let c = Config::from_settings(&json!({"device_name": "  Office  "}));
    assert_eq!(device_name(&c), "Office");
    let c = Config::from_settings(&json!({}));
    assert!(!device_name(&c).is_empty());
}

// ---------------------------------------------------------------------------
// Live tests (Windows desktop). They put their own test data on the real
// clipboard and restore the previous text afterwards (other formats of what
// was there are lost). Run explicitly:
// cargo test -p samtix-module-clipboard live_ -- --ignored --test-threads=1
// ---------------------------------------------------------------------------

#[cfg(windows)]
mod live {
    use std::time::Duration;

    use samtix_clipboard_core::history::Content;
    use samtix_platform::clipboard_tool::{self as clip, ClipData, ReadRequest};

    use super::*;

    struct Restore(Option<String>);

    impl Restore {
        fn save() -> Self {
            let text = clip::read_clipboard(&ReadRequest {
                text: true,
                max_bytes: 4 << 20,
                ..Default::default()
            })
            .ok()
            .and_then(|d| d.text);
            Self(text)
        }
    }

    impl Drop for Restore {
        fn drop(&mut self) {
            if let Some(t) = self.0.take() {
                let _ = clip::write_clipboard(&ClipData {
                    text: Some(t),
                    ..Default::default()
                });
            }
        }
    }

    fn copy_as_app(text: &str, private: bool) {
        clip::write_clipboard(&ClipData {
            text: Some(text.into()),
            unmarked: true,
            private,
            ..Default::default()
        })
        .expect("write");
        clip::pump_messages(Duration::from_millis(150));
    }

    fn enabled(settings: Value) -> (Clipboard, tempfile::TempDir) {
        let dir = tempfile::tempdir().expect("tmp");
        let mut m = Clipboard::new();
        let ctx = ModuleContext {
            config_dir: dir.path().to_owned(),
            language: "en".into(),
        };
        m.enable(&ctx, &settings).expect("enable");
        (m, dir)
    }

    fn texts(m: &Clipboard) -> Vec<String> {
        let s = m.shared.as_ref().expect("on").lock().expect("lock");
        s.history
            .entries()
            .iter()
            .filter_map(|e| match &e.content {
                Content::Text(t) => Some(t.text.clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    #[ignore = "uses the real clipboard"]
    fn live_history_capture_and_privacy_skip() {
        let _restore = Restore::save();
        let (mut m, _dir) = enabled(cfg::default_settings());
        copy_as_app("Samtix live one", false);
        copy_as_app("Samtix live secret", true);
        copy_as_app("Samtix live two", false);
        // Samtix's own writes are not recorded again.
        clip::write_clipboard(&ClipData {
            text: Some("Samtix own write".into()),
            ..Default::default()
        })
        .expect("own");
        clip::pump_messages(Duration::from_millis(150));
        assert_eq!(texts(&m), ["Samtix live two", "Samtix live one"]);
        m.disable().expect("disable");
        assert!(!clip::is_watching(), "listener removed when off");
    }

    #[test]
    #[ignore = "uses the real clipboard"]
    fn live_paste_stack_order() {
        let _restore = Restore::save();
        for (order, expect) in [
            ("fifo", ["Samtix A", "Samtix B", "Samtix C"]),
            ("lifo", ["Samtix C", "Samtix B", "Samtix A"]),
        ] {
            let (mut m, _dir) = enabled(json!({"history_enabled": false, "stack_order": order}));
            assert!(!clip::is_watching(), "nothing watches while idle");
            let shared = Arc::clone(m.shared.as_ref().expect("on"));
            m.on_hotkey(ACTION_STACK).expect("start");
            assert!(clip::stack_keys_grabbed() && clip::is_watching());
            for t in ["Samtix A", "Samtix B", "Samtix C"] {
                copy_as_app(t, false);
            }
            // Drive the stack as Ctrl+V would, without sending keys.
            let mut pasted = Vec::new();
            for _ in 0..3 {
                on_stack_key(&shared, StackKey::Paste);
                let d = clip::read_clipboard(&ReadRequest {
                    text: true,
                    max_bytes: 1 << 20,
                    ..Default::default()
                })
                .expect("read");
                pasted.push(d.text.unwrap_or_default());
            }
            assert_eq!(pasted, expect, "{order}");
            assert!(!clip::stack_keys_grabbed(), "ends after the last item");
            assert!(!clip::is_watching());
            m.disable().expect("disable");
        }
    }
}
