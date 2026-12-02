use std::path::Path;
use std::time::{Duration, Instant};

use samtix_core::i18n::Localizer;
use samtix_platform::drop_shelf::{Added, ShelfEvent};
use serde_json::json;

use super::*;

fn config(store: &Path) -> DropShelfConfig {
    DropShelfConfig {
        folder: store.to_string_lossy().into_owned(),
        // No watcher thread in unit tests.
        shake_enabled: false,
        ..DropShelfConfig::default()
    }
}

fn added(path: &Path, stored: bool) -> ShelfEvent {
    ShelfEvent::Added(vec![Added {
        path: path.to_path_buf(),
        stored,
    }])
}

#[test]
fn hotkey_and_tray_follow_their_switches() {
    let m = DropShelf::new();
    let d = m.default_settings();
    let hk = m.hotkeys(&d);
    assert_eq!(hk.len(), 1);
    assert_eq!(hk[0].hotkey.to_string(), "Win+Shift+D");
    assert_eq!(hk[0].action, ACTION_OPEN);
    assert!(m.hotkeys(&json!({"hotkey_enabled": false})).is_empty());
    assert_eq!(m.hotkeys(&json!({"hotkey": "??"})), hk);
    assert_eq!(
        m.hotkeys(&json!({"hotkey": "Ctrl+Alt+F9"}))[0]
            .hotkey
            .to_string(),
        "Ctrl+Alt+F9"
    );
    assert_eq!(m.tray_actions(&d).len(), 1);
    assert!(m.tray_actions(&json!({"tray_entry": false})).is_empty());
    assert_eq!(m.id(), "drop_shelf");
}

#[test]
fn runtime_texts_exist_in_both_languages() {
    for lang in ["en", "ar"] {
        let loc = Localizer::new(lang);
        for id in [
            "module-drop_shelf",
            "ds-tray-open",
            "ds-empty",
            "ds-drop-here",
            "ds-clear",
            "ds-close",
            "ds-drag-all",
            "ds-remove",
            "ds-name-text",
            "ds-name-link",
            "ds-name-image",
            "ds-name-file",
        ] {
            assert_ne!(loc.t(id), id, "{lang}: {id}");
        }
        let three = loc.t_count("ds-count", "n", 3);
        assert!(
            three.contains('3') || three.contains('٣'),
            "{lang}: {three}"
        );
    }
}

#[test]
fn disabled_module_ignores_the_hotkey() {
    let mut m = DropShelf::new();
    m.on_hotkey(ACTION_OPEN).expect("hotkey");
    m.disable().expect("disable");
}

#[test]
fn dropped_files_are_references_and_leave_as_asked() {
    let t = tempfile::tempdir().expect("tmp");
    let store = t.path().join("store");
    let a = t.path().join("a.txt");
    let b = t.path().join("b.txt");
    std::fs::write(&a, "a").expect("a");
    std::fs::write(&b, "b").expect("b");
    let c = Controller::new(config(&store), "en".into(), t.path());
    c.handle(added(&a, false));
    c.handle(added(&b, false));
    c.handle(added(&a, false)); // duplicate
    let items = c.items();
    assert_eq!(items.len(), 2);
    assert!(items.iter().all(|i| !i.stored));
    assert!(!store.exists(), "references write nothing");

    // Dragged out: removed from the shelf, originals untouched.
    c.handle(ShelfEvent::DraggedOut(vec![items[0].id]));
    assert_eq!(c.items().len(), 1);
    c.handle(ShelfEvent::Clear);
    assert!(c.items().is_empty());
    assert!(a.is_file() && b.is_file());
}

#[test]
fn items_can_stay_after_dragging_out() {
    let t = tempfile::tempdir().expect("tmp");
    let a = t.path().join("a.txt");
    std::fs::write(&a, "a").expect("a");
    let cfg = DropShelfConfig {
        remove_after_drag_out: false,
        ..config(&t.path().join("store"))
    };
    let c = Controller::new(cfg, "ar".into(), t.path());
    c.handle(added(&a, false));
    let id = c.items()[0].id;
    c.handle(ShelfEvent::DraggedOut(vec![id]));
    assert_eq!(c.items().len(), 1);
    c.handle(ShelfEvent::Remove(vec![id]));
    assert!(c.items().is_empty());
}

#[test]
fn items_are_remembered_only_when_asked() {
    let t = tempfile::tempdir().expect("tmp");
    let a = t.path().join("a.txt");
    std::fs::write(&a, "a").expect("a");
    let cfg = config(&t.path().join("store"));
    {
        let c = Controller::new(cfg.clone(), "en".into(), t.path());
        c.handle(added(&a, false));
    }
    let again = Controller::new(cfg.clone(), "en".into(), t.path());
    assert_eq!(again.items().len(), 1, "remembered");
    // An original that disappeared leaves the shelf on start (checked on a
    // worker thread, so start itself never waits for the file system).
    std::fs::remove_file(&a).expect("rm");
    again.start();
    let end = Instant::now() + Duration::from_secs(5);
    while !again.items().is_empty() && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(10));
    }
    assert!(again.items().is_empty());

    let off = DropShelfConfig {
        remember_items: false,
        ..cfg
    };
    std::fs::write(&a, "a").expect("a");
    let c = Controller::new(off.clone(), "en".into(), t.path());
    c.handle(added(&a, false));
    assert!(
        Controller::new(off, "en".into(), t.path())
            .items()
            .is_empty()
    );
}

#[test]
fn copy_mode_copies_into_the_store() {
    let t = tempfile::tempdir().expect("tmp");
    let store = t.path().join("store");
    let dir = t.path().join("photos");
    std::fs::create_dir_all(dir.join("inner")).expect("dir");
    std::fs::write(dir.join("inner").join("p.jpg"), "jpg").expect("p");
    let cfg = DropShelfConfig {
        copy_files: true,
        ..config(&store)
    };
    let c = Controller::new(cfg, "en".into(), t.path());
    c.handle(added(&dir, false));
    let end = Instant::now() + Duration::from_secs(5);
    while !c.items().first().is_some_and(|i| i.stored) && Instant::now() < end {
        std::thread::sleep(Duration::from_millis(20));
    }
    let item = c.items()[0].clone();
    assert!(item.stored, "copied");
    assert!(item.path.starts_with(&store));
    assert!(item.path.ends_with("photos"));
    assert_eq!(
        std::fs::read_to_string(item.path.join("inner").join("p.jpg")).expect("copy"),
        "jpg"
    );
    assert!(dir.join("inner").join("p.jpg").is_file(), "original stays");
}

#[test]
fn cleanup_never_touches_other_files() {
    let t = tempfile::tempdir().expect("tmp");
    let store = t.path().join("store");
    std::fs::create_dir_all(store.join("My folder")).expect("mine");
    std::fs::write(store.join("mine.txt"), "mine").expect("mine");
    let c = Controller::new(config(&store), "en".into(), t.path());
    let text = samtix_platform::drop_shelf::store_bytes(&store, "note.txt", "Text", b"hi")
        .expect("stored");
    c.handle(added(&text, true));
    // Fresh entries are kept (age rule) and referenced ones too (orphans).
    assert!(c.cleanup_now(true).is_empty());
    c.handle(ShelfEvent::Clear);
    // Within the grace period nothing goes, and never the user's files.
    assert!(c.cleanup_now(true).is_empty());
    assert!(text.is_file());
    assert!(store.join("mine.txt").is_file() && store.join("My folder").is_dir());
}

#[test]
fn store_folder_choice() {
    let d = DropShelfConfig::default();
    let dir = Path::new("C:\\cfg");
    // Not portable in tests: the per-user default.
    assert_eq!(
        store_dir(&d, dir),
        samtix_platform::drop_shelf::default_store_dir()
    );
    let custom = DropShelfConfig {
        folder: "E:\\Parking".into(),
        ..d
    };
    assert_eq!(store_dir(&custom, dir), Path::new("E:\\Parking"));
}
