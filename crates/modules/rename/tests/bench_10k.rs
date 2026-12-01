//! Phase 4 acceptance benchmark: rename 10,000 files in under 2 seconds, then
//! undo and get exactly the original names back.
//!
//! Creates 10,000 files in a temp folder, so it is opt-in:
//!
//! ```text
//! cargo test -p samtix-module-rename --release --test bench_10k -- --ignored --nocapture
//! ```

use std::fs;
use std::path::Path;
use std::time::Instant;

use samtix_module_rename::files::{self, NameCache};
use samtix_rename_core::{ApplyTo, Journal, Limits, Options, Status, preview};

const N: usize = 10_000;

fn listing(dir: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(dir)
        .expect("read_dir")
        .flatten()
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort();
    v
}

#[test]
#[ignore = "creates 10,000 files; run with --ignored (see file header)"]
fn rename_10k_files_under_2s_and_undo_exactly() {
    let tmp = tempfile::tempdir().expect("tempdir");
    let dir = tmp.path().join("bench");
    fs::create_dir(&dir).expect("mkdir");
    for i in 0..N {
        fs::write(dir.join(format!("IMG_{i:05}.jpg")), i.to_string()).expect("write");
    }
    let before = listing(&dir);

    let t_scan = Instant::now();
    let items = files::scan(std::slice::from_ref(&dir));
    let scan = t_scan.elapsed();
    assert_eq!(items.len(), N + 1);

    let opts = Options {
        search: r"IMG_(\d+)".into(),
        replace: "photo_$YYYY$MM$DD_${start=1,padding=5}_$1".into(),
        use_regex: true,
        apply_to: ApplyTo::NameOnly,
        include_folders: false,
        ..Options::default()
    };
    let t_preview = Instant::now();
    let mut cache = NameCache::default();
    let p = preview(&items, &opts, &Limits::native(), |path| cache.exists(path)).expect("preview");
    let preview_time = t_preview.elapsed();
    assert_eq!(p.iter().filter(|p| p.status == Status::Rename).count(), N);

    let t_apply = Instant::now();
    let out = files::apply(&items, &p);
    let apply_time = t_apply.elapsed();
    assert!(out.failed.is_empty(), "{:?}", out.failed.first());
    assert_eq!(out.done.len(), N);

    let jpath = tmp.path().join("journal.json");
    let t_journal = Instant::now();
    files::save_journal(&jpath, &Journal::new(out.done)).expect("journal");
    let journal_time = t_journal.elapsed();

    let t_undo = Instant::now();
    let undo = files::undo(&jpath).expect("undo").expect("journal present");
    let undo_time = t_undo.elapsed();
    assert!(undo.failed.is_empty(), "{:?}", undo.failed.first());
    assert_eq!(listing(&dir), before, "undo must restore exactly");
    for i in [0, 4_242, N - 1] {
        let content = fs::read_to_string(dir.join(format!("IMG_{i:05}.jpg"))).expect("read");
        assert_eq!(content, i.to_string());
    }

    println!(
        "scan {scan:?} | preview {preview_time:?} | rename {apply_time:?} | journal {journal_time:?} | undo {undo_time:?}"
    );
    let total = preview_time + apply_time + journal_time;
    assert!(
        total.as_secs_f64() < 2.0,
        "preview + rename + journal took {total:?} (target < 2 s)"
    );
}
