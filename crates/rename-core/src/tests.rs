//! Engine acceptance tests (Phase 4): regex, counter, dates, Arabic,
//! conflicts, execution order and undo, against an in-memory file system.

use std::io;
use std::path::{Path, PathBuf};

use crate::*;

// ---------------------------------------------------------------------------
// Helpers

fn opts(search: &str, replace: &str) -> Options {
    Options {
        search: search.into(),
        replace: replace.into(),
        ..Options::default()
    }
}

fn re(search: &str, replace: &str) -> Options {
    Options {
        use_regex: true,
        ..opts(search, replace)
    }
}

fn files(names: &[&str]) -> Vec<Item> {
    names.iter().map(|n| Item::new("C:/d", *n, false)).collect()
}

fn none(_: &Path) -> bool {
    false
}

/// New names (or the old one when unchanged).
fn names(items: &[Item], o: &Options) -> Vec<String> {
    let p = preview(items, o, &Limits::WINDOWS, none).expect("valid options");
    items
        .iter()
        .zip(p)
        .map(|(i, p)| p.new_name.unwrap_or_else(|| i.name.clone()))
        .collect()
}

fn one(name: &str, o: &Options) -> String {
    names(&files(&[name]), o).remove(0)
}

// ---------------------------------------------------------------------------
// Search and replace

#[test]
fn literal_first_or_all() {
    assert_eq!(one("aaa.txt", &opts("a", "b")), "baa.txt");
    let all = Options {
        match_all: true,
        ..opts("a", "b")
    };
    assert_eq!(one("aaa.txt", &all), "bbb.txt");
    // Literal mode does not interpret regex syntax.
    assert_eq!(one("a.b.c", &opts(".", "_")), "a_b.c");
    assert_eq!(one("x(1).txt", &opts("(1)", "")), "x.txt");
    // `$1` is plain text without regex.
    assert_eq!(one("abc", &opts("b", "$1")), "a$1c");
}

#[test]
fn case_sensitivity() {
    assert_eq!(one("Photo.JPG", &opts("photo", "img")), "img.JPG");
    let cs = Options {
        case_sensitive: true,
        ..opts("photo", "img")
    };
    assert_eq!(one("Photo.JPG", &cs), "Photo.JPG");
    // Case-insensitive Arabic/Unicode works too.
    assert_eq!(one("ÉTÉ.txt", &opts("été", "summer")), "summer.txt");
}

#[test]
fn regex_captures() {
    assert_eq!(
        one("IMG_2024_05.jpg", &re(r"IMG_(\d+)_(\d+)", "$2-$1")),
        "05-2024.jpg"
    );
    // `$1` followed by letters still means group 1 (rendered as `${1}`).
    assert_eq!(one("ab", &re("(a)(b)", "$1x$2")), "axb");
    assert_eq!(one("ab", &re("(?P<first>a)", "${first}${first}")), "aab");
    assert_eq!(one("abc", &re("b", "[$0]")), "a[b]c");
    assert_eq!(one("abc", &re("b", "$$")), "a$c");
    let all = Options {
        match_all: true,
        ..re(r"\s+", "_")
    };
    assert_eq!(one("my  holiday  photo.png", &all), "my_holiday_photo.png");
    assert_eq!(
        one("my  holiday  photo.png", &re(r"\s+", "_")),
        "my_holiday  photo.png"
    );
    // Anchors.
    assert_eq!(one("report.txt", &re("^", "2026 - ")), "2026 - report.txt");
}

#[test]
fn invalid_regex_is_an_error() {
    let e = preview(&files(&["a"]), &re("(", "x"), &Limits::WINDOWS, none);
    assert!(matches!(e, Err(PlanError::InvalidRegex(_))));
}

#[test]
fn apply_to_name_extension_both() {
    let name_only = Options {
        apply_to: ApplyTo::NameOnly,
        match_all: true,
        ..opts("a", "o")
    };
    assert_eq!(one("banana.tar.a", &name_only), "bonono.tor.a");
    let ext_only = Options {
        apply_to: ApplyTo::ExtensionOnly,
        ..opts("jpeg", "jpg")
    };
    assert_eq!(one("jpeg.jpeg", &ext_only), "jpeg.jpg");
    assert_eq!(one("noext", &ext_only), "noext");
    // Folders always use the whole name and are skipped by extension-only.
    let mut items = vec![Item::new("C:/d", "a.jpeg", true)];
    let p = preview(&items, &ext_only, &Limits::WINDOWS, none).expect("ok");
    assert_eq!(p[0].status, Status::Excluded);
    items[0].is_dir = true;
    let p = preview(
        &items,
        &Options {
            match_all: true,
            ..name_only
        },
        &Limits::WINDOWS,
        none,
    )
    .expect("ok");
    assert_eq!(p[0].new_name.as_deref(), Some("o.jpeg"));
    // Dot files have no extension.
    let both = opts("git", "hg");
    assert_eq!(one(".gitignore", &both), ".hgignore");
}

#[test]
fn trims_spaces_and_trailing_dots() {
    assert_eq!(one("name.txt", &opts(".txt", ". ")), "name");
    assert_eq!(one("x", &re("^x$", "  y  ")), "y");
}

#[test]
fn case_transforms_respect_scope() {
    let up = Options {
        text_case: TextCase::Upper,
        ..Options::default()
    };
    assert_eq!(one("photo.jpg", &up), "PHOTO.JPG");
    let up_name = Options {
        apply_to: ApplyTo::NameOnly,
        ..up.clone()
    };
    assert_eq!(one("photo.jpg", &up_name), "PHOTO.jpg");
    let low_ext = Options {
        apply_to: ApplyTo::ExtensionOnly,
        text_case: TextCase::Lower,
        ..Options::default()
    };
    assert_eq!(one("PHOTO.JPG", &low_ext), "PHOTO.jpg");
    let title = Options {
        text_case: TextCase::Title,
        ..Options::default()
    };
    assert_eq!(one("the art of war.PDF", &title), "The Art of War.PDF");
    // Combined with a replacement.
    let both = Options {
        text_case: TextCase::Capitalize,
        match_all: true,
        ..opts("_", " ")
    };
    assert_eq!(one("hello_big_world.txt", &both), "Hello Big World.txt");
}

#[test]
fn filters_files_folders_subfolders() {
    let mut items = vec![
        Item::new("C:/d", "a1", false),
        Item::new("C:/d", "a2", true),
        Item::new("C:/d/a2", "a3", false),
    ];
    items[2].depth = 1;
    let base = opts("a", "b");
    let st = |o: &Options| -> Vec<Status> {
        preview(&items, o, &Limits::WINDOWS, none)
            .expect("ok")
            .into_iter()
            .map(|p| p.status)
            .collect()
    };
    use Status::{Excluded as X, Rename as R};
    assert_eq!(st(&base), [R, R, R]);
    assert_eq!(
        st(&Options {
            include_files: false,
            ..base.clone()
        }),
        [X, R, X]
    );
    assert_eq!(
        st(&Options {
            include_folders: false,
            ..base.clone()
        }),
        [R, X, R]
    );
    assert_eq!(
        st(&Options {
            include_subfolders: false,
            ..base.clone()
        }),
        [R, R, X]
    );
}

#[test]
fn subfolder_levels_limit_nested_items() {
    // Selected folder d (0) > a.txt (1), s1 (1) > b.txt (2), s2 (2) > c.txt (3)
    let mut items = vec![
        Item::new("C:/", "d", true),
        Item::new("C:/d", "a.txt", false),
        Item::new("C:/d", "s1", true),
        Item::new("C:/d/s1", "b.txt", false),
        Item::new("C:/d/s1", "s2", true),
        Item::new("C:/d/s1/s2", "c.txt", false),
    ];
    for (item, depth) in items.iter_mut().zip([0, 1, 1, 2, 2, 3]) {
        item.depth = depth;
    }
    let base = opts("", "");
    let st = |o: &Options| -> Vec<bool> {
        preview(&items, o, &Limits::WINDOWS, none)
            .expect("ok")
            .into_iter()
            .map(|p| p.status != Status::Excluded)
            .collect()
    };
    let with = |levels: u32, sub: bool| Options {
        subfolder_levels: levels,
        include_subfolders: sub,
        text_case: TextCase::Upper,
        ..base.clone()
    };
    assert_eq!(st(&with(0, true)), [true; 6], "0 = all levels");
    assert_eq!(st(&with(1, true)), [true, true, true, false, false, false]);
    assert_eq!(st(&with(2, true)), [true, true, true, true, true, false]);
    assert_eq!(st(&with(3, true)), [true; 6]);
    assert_eq!(st(&with(99, true)), [true; 6]);
    // Subfolders off wins over any level: only the selection itself.
    assert_eq!(
        st(&with(2, false)),
        [true, false, false, false, false, false]
    );
}

#[test]
fn subfolder_levels_depth_rule() {
    let o = Options {
        subfolder_levels: 2,
        ..Options::default()
    };
    assert!(o.includes_depth(0) && o.includes_depth(1) && o.includes_depth(2));
    assert!(!o.includes_depth(3));
    assert!(Options::default().includes_depth(130));
    let off = Options {
        include_subfolders: false,
        ..Options::default()
    };
    assert!(off.includes_depth(0) && !off.includes_depth(1));
}

#[test]
fn options_without_levels_still_load() {
    // Options saved by 0.1.0 have no `subfolder_levels`: all levels.
    let o: Options = serde_json::from_str(r#"{"search":"a","include_subfolders":true}"#)
        .expect("old options parse");
    assert_eq!(o.subfolder_levels, 0);
    assert_eq!(o.search, "a");
}

// ---------------------------------------------------------------------------
// Counter

#[test]
fn counter_numbers_matching_items_only() {
    let items = files(&["a.jpg", "skip.png", "b.jpg", "c.jpg"]);
    let o = re(r".*\.jpg$", "photo_${start=1,increment=1,padding=3}.jpg");
    assert_eq!(
        names(&items, &o),
        [
            "photo_001.jpg",
            "skip.png",
            "photo_002.jpg",
            "photo_003.jpg"
        ]
    );
}

#[test]
fn counter_defaults_and_steps() {
    let items = files(&["x", "y", "z"]);
    assert_eq!(names(&items, &re(".+", "${}")), ["0", "1", "2"]);
    assert_eq!(
        names(&items, &re(".+", "$0-${start=10,increment=-5}")),
        ["x-10", "y-5", "z-0"]
    );
    // Literal search works with counters too.
    let items = files(&["IMG.png", "IMG.png.bak"]);
    assert_eq!(
        names(&items, &opts("IMG", "pic${start=1,padding=2}")),
        ["pic01.png", "pic02.png.bak"]
    );
}

#[test]
fn counter_skips_unchecked_items() {
    let mut items = files(&["a", "b", "c"]);
    items[1].selected = false;
    let p = preview(&items, &re(".+", "n${start=1}"), &Limits::WINDOWS, none).expect("ok");
    assert_eq!(p[0].new_name.as_deref(), Some("n1"));
    assert_eq!(p[1].status, Status::Unchecked);
    assert_eq!(p[2].new_name.as_deref(), Some("n2"));
}

// ---------------------------------------------------------------------------
// Dates

#[test]
fn date_variables_from_item_times() {
    let mut items = files(&["scan.pdf"]);
    items[0].modified = Some(LocalDateTime {
        year: 2025,
        month: 1,
        day: 9,
        hour: 14,
        minute: 3,
        second: 7,
        millis: 120,
    });
    items[0].created = Some(LocalDateTime::new(2019, 11, 30, 8, 0, 0));
    let o = Options {
        apply_to: ApplyTo::NameOnly,
        ..re("^", "$YYYY-$MM-$DD $hh$mm$ss ")
    };
    assert_eq!(names(&items, &o), ["2025-01-09 140307 scan.pdf"]);
    let created = Options {
        time_source: TimeSource::Created,
        ..o.clone()
    };
    assert_eq!(names(&items, &created), ["2019-11-30 080000 scan.pdf"]);
    let words = Options {
        date_names: DateNames::Ar,
        ..re("^scan", "$DDDD $D $MMMM $YY $HH$tt")
    };
    assert_eq!(names(&items, &words), ["الخميس 9 يناير 25 02pm.pdf"]);
    // `$$` keeps a literal `$YYYY`.
    assert_eq!(names(&items, &re("scan", "$$YYYY")), ["$YYYY.pdf"]);
}

#[test]
fn dates_and_counter_together() {
    let mut items = files(&["a.jpg", "b.jpg"]);
    for it in &mut items {
        it.modified = Some(LocalDateTime::new(2026, 12, 1, 9, 30, 0));
    }
    let o = Options {
        apply_to: ApplyTo::NameOnly,
        ..re(".+", "$YYYY$MM$DD_${start=1,padding=2}")
    };
    assert_eq!(names(&items, &o), ["20261201_01.jpg", "20261201_02.jpg"]);
}

// ---------------------------------------------------------------------------
// Arabic

#[test]
fn arabic_options_on_new_names() {
    let o = Options {
        arabic: ArabicOptions {
            strip_tashkeel: true,
            normalize_hamza: true,
            digits: Digits::Western,
            ..ArabicOptions::default()
        },
        ..Options::default()
    };
    assert_eq!(one("أَحْمَد ٢٠٢٦.pdf", &o), "احمد 2026.pdf");
    // Scope: name only keeps the extension untouched.
    let to_indic = Options {
        apply_to: ApplyTo::NameOnly,
        arabic: ArabicOptions {
            digits: Digits::ArabicIndic,
            ..ArabicOptions::default()
        },
        ..Options::default()
    };
    assert_eq!(one("تقرير 12.mp3", &to_indic), "تقرير ١٢.mp3");
    // Arabic search and replace with a capture.
    assert_eq!(
        one("فاتورة رقم 15.pdf", &re(r"فاتورة رقم (\d+)", "فاتورة-$1")),
        "فاتورة-15.pdf"
    );
    let taa = Options {
        apply_to: ApplyTo::NameOnly,
        arabic: ArabicOptions {
            taa_marbuta: true,
            alef_maqsura: true,
            ..ArabicOptions::default()
        },
        ..Options::default()
    };
    assert_eq!(one("رحلة إلى مكة.jpg", &taa), "رحله إلي مكه.jpg");
}

// ---------------------------------------------------------------------------
// Conflicts

fn statuses(items: &[Item], o: &Options, exists: impl Fn(&Path) -> bool) -> Vec<Option<Conflict>> {
    preview(items, o, &Limits::WINDOWS, exists)
        .expect("ok")
        .into_iter()
        .map(|p| p.conflict)
        .collect()
}

#[test]
fn conflict_invalid_and_reserved() {
    assert_eq!(
        statuses(&files(&["a.txt"]), &opts("a", "a:b"), none),
        [Some(Conflict::InvalidChar)]
    );
    assert_eq!(
        statuses(&files(&["a.txt"]), &opts("a", "x|y"), none),
        [Some(Conflict::InvalidChar)]
    );
    assert_eq!(
        statuses(&files(&["a.txt"]), &opts("a", "CON"), none),
        [Some(Conflict::ReservedName)]
    );
    assert_eq!(
        statuses(&files(&["a.txt"]), &opts("a.txt", "  "), none),
        [Some(Conflict::Empty)]
    );
    assert_eq!(
        statuses(&files(&["a.txt", "b.txt"]), &opts("zzz", "y"), none),
        [None, None]
    );
}

#[test]
fn conflict_path_too_long() {
    let parent = format!("C:/{}", "p".repeat(200));
    let items = vec![Item::new(&parent, "a.txt", false)];
    let long = "n".repeat(60);
    let p = preview(&items, &opts("a", &long), &Limits::WINDOWS, none).expect("ok");
    assert_eq!(p[0].conflict, Some(Conflict::PathTooLong));
    let p = preview(&items, &opts("a", "short"), &Limits::WINDOWS, none).expect("ok");
    assert_eq!(p[0].status, Status::Rename);
}

#[test]
fn conflict_duplicates() {
    let items = files(&["a1.txt", "a2.txt", "b.txt"]);
    let o = re(r"a\d", "same");
    assert_eq!(
        statuses(&items, &o, none),
        [Some(Conflict::Duplicate), Some(Conflict::Duplicate), None]
    );
    // Case-insensitive on Windows: "x.TXT" and "x.txt" collide.
    let items2 = files(&["a1.TXT", "a2.txt"]);
    assert_eq!(
        statuses(&items2, &re("^(a1|a2)", "x"), none),
        [Some(Conflict::Duplicate), Some(Conflict::Duplicate)]
    );
    // Same name in different folders is fine.
    let items3 = vec![
        Item::new("C:/x", "a1", false),
        Item::new("C:/y", "a2", false),
    ];
    assert_eq!(statuses(&items3, &re(r"a\d", "same"), none), [None, None]);
}

fn rename_to(new: &str) -> Preview {
    Preview {
        new_name: Some(new.into()),
        status: Status::Rename,
        conflict: None,
    }
}

#[test]
fn conflict_with_existing_names() {
    // b.txt is on disk but not part of the selection.
    let on_disk = |p: &Path| p.ends_with("b.txt");
    assert_eq!(
        statuses(&files(&["a.txt"]), &opts("a", "b"), on_disk),
        [Some(Conflict::Exists)]
    );
    // b.txt is in the list and keeps its name → conflict.
    assert_eq!(
        statuses(&files(&["a.txt", "b.txt"]), &re("^a", "b"), none),
        [Some(Conflict::Exists), None]
    );
    // b.txt is in the list and is renamed away → allowed (swap).
    let items = files(&["a.txt", "b.txt"]);
    let mut p = vec![rename_to("b.txt"), rename_to("a.txt")];
    plan::mark_conflicts(&items, &mut p, &Limits::WINDOWS, |_| true);
    assert_eq!(p[0].status, Status::Rename);
    assert_eq!(p[1].status, Status::Rename);
    // Case-only change of the item itself is not a collision.
    assert_eq!(
        statuses(&files(&["photo.jpg"]), &opts("photo", "Photo"), |_| true),
        [None]
    );
}

#[test]
fn conflict_cascades_through_blocked_items() {
    // a → b, b → c, and c.txt is on disk: b is blocked, so b keeps its name,
    // which blocks a as well.
    let items = files(&["a.txt", "b.txt"]);
    let mut p = vec![rename_to("b.txt"), rename_to("c.txt")];
    plan::mark_conflicts(&items, &mut p, &Limits::WINDOWS, |p: &Path| {
        p.ends_with("c.txt")
    });
    assert_eq!(p[1].conflict, Some(Conflict::Exists));
    assert_eq!(p[0].conflict, Some(Conflict::Exists));
    // An unticked item keeps its name too.
    let mut items = files(&["a.txt", "b.txt"]);
    items[1].selected = false;
    let mut p = vec![
        rename_to("b.txt"),
        Preview {
            status: Status::Unchecked,
            ..rename_to("z.txt")
        },
    ];
    plan::mark_conflicts(&items, &mut p, &Limits::WINDOWS, none);
    assert_eq!(p[0].conflict, Some(Conflict::Exists));
}

// ---------------------------------------------------------------------------
// In-memory file system (case-insensitive like NTFS)

#[derive(Debug, Default)]
struct MemFs {
    /// Full paths with `/` separators, as stored (case preserved).
    entries: Vec<String>,
    log: Vec<(String, String)>,
    fail_on: Option<String>,
}

fn norm(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/")
}

impl MemFs {
    fn new(paths: &[&str]) -> Self {
        Self {
            entries: paths.iter().map(|s| (*s).to_owned()).collect(),
            ..Self::default()
        }
    }

    fn find(&self, p: &str) -> Option<usize> {
        let l = p.to_lowercase();
        self.entries.iter().position(|e| e.to_lowercase() == l)
    }

    fn sorted(&self) -> Vec<String> {
        let mut v = self.entries.clone();
        v.sort();
        v
    }
}

impl RenameFs for MemFs {
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()> {
        let (from, to) = (norm(from), norm(to));
        if self.fail_on.as_deref() == Some(to.as_str()) {
            return Err(io::Error::other("injected failure"));
        }
        let src = self
            .find(&from)
            .ok_or_else(|| io::Error::from(io::ErrorKind::NotFound))?;
        if let Some(dst) = self.find(&to)
            && dst != src
        {
            return Err(io::Error::from(io::ErrorKind::AlreadyExists));
        }
        let old = self.entries[src].clone();
        let prefix = format!("{}/", old.to_lowercase());
        for e in &mut self.entries {
            if *e == old {
                e.clone_from(&to);
            } else if e.to_lowercase().starts_with(&prefix) {
                *e = format!("{to}/{}", &e[prefix.len()..]);
            }
        }
        self.log.push((from, to));
        Ok(())
    }

    fn exists(&self, path: &Path) -> bool {
        self.find(&norm(path)).is_some()
    }
}

fn item_from(path: &str, is_dir: bool, depth: u32) -> Item {
    let p = PathBuf::from(path);
    let mut it = Item::new(
        p.parent().map(Path::to_path_buf).unwrap_or_default(),
        p.file_name()
            .map(|s| s.to_string_lossy().into_owned())
            .unwrap_or_default(),
        is_dir,
    );
    it.depth = depth;
    it
}

// ---------------------------------------------------------------------------
// Ordering, execution, undo

#[test]
fn deepest_first_order() {
    let ops = vec![
        RenameOp::new("r", "dir", "DIR2"),
        RenameOp::new("r/dir", "f.txt", "g.txt"),
        RenameOp::new("r/dir/sub", "x", "y"),
        RenameOp::new("r", "top.txt", "TOP.txt"),
        RenameOp::new("r/dir", "sub", "SUB2"),
    ];
    let ordered = order(ops);
    let parents: Vec<&str> = ordered.iter().map(|o| o.from.as_str()).collect();
    assert_eq!(parents, ["x", "f.txt", "sub", "dir", "top.txt"]);
}

#[test]
fn execute_tree_then_undo_restores_exactly() {
    let original = [
        "r",
        "r/Photos",
        "r/Photos/IMG_1.jpg",
        "r/Photos/IMG_2.jpg",
        "r/Photos/2024",
        "r/Photos/2024/IMG_3.jpg",
        "r/IMG_notes.txt",
    ];
    let mut fs = MemFs::new(&original);
    let items = vec![
        item_from("r/Photos", true, 0),
        item_from("r/Photos/IMG_1.jpg", false, 1),
        item_from("r/Photos/IMG_2.jpg", false, 1),
        item_from("r/Photos/2024", true, 1),
        item_from("r/Photos/2024/IMG_3.jpg", false, 2),
        item_from("r/IMG_notes.txt", false, 0),
    ];
    let o = Options {
        text_case: TextCase::Upper,
        apply_to: ApplyTo::NameOnly,
        ..opts("IMG_", "pic-")
    };
    let p = preview(&items, &o, &Limits::WINDOWS, |path| fs.exists(path)).expect("ok");
    let ops = ops_from_preview(&items, &p);
    // Deepest first: the file in 2024/ before files in Photos/ before Photos.
    assert_eq!(ops[0].from, "IMG_3.jpg");
    assert_eq!(ops.last().map(|o| o.from.as_str()), Some("IMG_notes.txt"));
    let photos = ops.iter().position(|o| o.from == "Photos");
    let img1 = ops.iter().position(|o| o.from == "IMG_1.jpg");
    assert!(img1 < photos);

    let outcome = execute(&mut fs, &ops, true);
    assert!(outcome.failed.is_empty(), "{:?}", outcome.failed);
    assert_eq!(
        fs.sorted(),
        [
            "r",
            "r/PHOTOS",
            "r/PHOTOS/2024",
            "r/PHOTOS/2024/PIC-3.jpg",
            "r/PHOTOS/PIC-1.jpg",
            "r/PHOTOS/PIC-2.jpg",
            "r/PIC-NOTES.txt",
        ]
    );

    // Journal round trip through JSON, then undo.
    let journal = Journal::new(outcome.done);
    let json = serde_json::to_string(&journal).expect("serialize");
    let journal: Journal = serde_json::from_str(&json).expect("deserialize");
    let undo = execute(&mut fs, &journal.undo_ops(), true);
    assert!(undo.failed.is_empty(), "{:?}", undo.failed);
    let mut expected: Vec<String> = original.iter().map(|s| (*s).to_owned()).collect();
    expected.sort();
    assert_eq!(fs.sorted(), expected);
    assert!(journal.remaining_after_undo(&undo).is_empty());
}

#[test]
fn swaps_and_chains_use_a_temporary_name() {
    let mut fs = MemFs::new(&["d", "d/a", "d/b", "d/c"]);
    // a → b, b → c, c → a (a cycle).
    let ops = vec![
        RenameOp::new("d", "a", "b"),
        RenameOp::new("d", "b", "c"),
        RenameOp::new("d", "c", "a"),
    ];
    // Tag contents by tracking the log: after the run every name exists once.
    let out = execute(&mut fs, &ops, true);
    assert!(out.failed.is_empty(), "{:?}", out.failed);
    assert_eq!(fs.sorted(), ["d", "d/a", "d/b", "d/c"]);
    // The real effect is visible in the log: the original `a` ended as `b`.
    let first_tmp = &fs.log[0].1;
    assert!(first_tmp.contains("~samtix-"), "{first_tmp}");
    assert!(fs.log.iter().any(|(f, t)| f == first_tmp && t == "d/b"));
    // Undo walks the cycle back.
    let journal = Journal::new(out.done);
    let undo = execute(&mut fs, &journal.undo_ops(), true);
    assert!(undo.failed.is_empty());
    assert_eq!(fs.sorted(), ["d", "d/a", "d/b", "d/c"]);
}

#[test]
fn case_only_rename_does_not_use_temp() {
    let mut fs = MemFs::new(&["d", "d/photo.jpg"]);
    let out = execute(
        &mut fs,
        &[RenameOp::new("d", "photo.jpg", "Photo.jpg")],
        true,
    );
    assert!(out.failed.is_empty());
    assert_eq!(fs.log.len(), 1);
    assert_eq!(fs.sorted(), ["d", "d/Photo.jpg"]);
}

#[test]
fn failures_are_reported_and_not_journaled() {
    let mut fs = MemFs::new(&["d", "d/a", "d/b", "d/x"]);
    fs.fail_on = Some("d/b2".into());
    let ops = vec![
        RenameOp::new("d", "a", "a2"),
        RenameOp::new("d", "b", "b2"),
        RenameOp::new("d", "missing", "m2"),
        RenameOp::new("d", "x", "a"), // a is free again after a → a2
    ];
    let out = execute(&mut fs, &ops, true);
    assert_eq!(out.done.len(), 2);
    assert_eq!(out.failed.len(), 2);
    assert_eq!(fs.sorted(), ["d", "d/a", "d/a2", "d/b"]);
    let journal = Journal::new(out.done);
    let undo = execute(&mut fs, &journal.undo_ops(), true);
    assert!(undo.failed.is_empty());
    assert_eq!(fs.sorted(), ["d", "d/a", "d/b", "d/x"]);
}

#[test]
fn deferred_failure_rolls_back_to_original() {
    // a → b while b is taken by an unrelated entry that never moves: the
    // executor parks a under a temp name, fails to finish, and restores it.
    let mut fs = MemFs::new(&["d", "d/a", "d/b"]);
    let out = execute(&mut fs, &[RenameOp::new("d", "a", "b")], true);
    assert_eq!(out.failed.len(), 1);
    assert!(out.done.is_empty());
    assert_eq!(fs.sorted(), ["d", "d/a", "d/b"]);
}

#[test]
fn partial_undo_keeps_what_is_left() {
    let journal = Journal::new(vec![
        RenameOp::new("d", "a", "b"),
        RenameOp::new("d", "c", "e"),
    ]);
    let mut fs = MemFs::new(&["d", "d/b", "d/e"]);
    fs.fail_on = Some("d/a".into());
    let undo = execute(&mut fs, &journal.undo_ops(), true);
    assert_eq!(undo.failed.len(), 1);
    let left = journal.remaining_after_undo(&undo);
    assert_eq!(left.entries, vec![RenameOp::new("d", "a", "b")]);
}

#[test]
fn options_deserialize_with_defaults() {
    let o: Options =
        serde_json::from_str(r#"{"search":"x","arabic":{"digits":"western"}}"#).expect("parse");
    assert_eq!(o.search, "x");
    assert!(o.include_files);
    assert_eq!(o.arabic.digits, Digits::Western);
    assert_eq!(o.apply_to, ApplyTo::Both);
}

#[test]
fn preview_10k_items_is_fast() {
    let items: Vec<Item> = (0..10_000)
        .map(|i| Item::new("C:/bench", format!("file_{i:05}.txt"), false))
        .collect();
    let o = Options {
        apply_to: ApplyTo::NameOnly,
        ..re(r"file_(\d+)", "doc_${start=1,padding=5}_$1")
    };
    let t = std::time::Instant::now();
    let p = preview(&items, &o, &Limits::WINDOWS, none).expect("ok");
    let elapsed = t.elapsed();
    assert!(p.iter().all(|p| p.status == Status::Rename));
    assert_eq!(p[9_999].new_name.as_deref(), Some("doc_10000_09999.txt"));
    // Generous bound so debug builds on slow CI pass; release is ~10 ms.
    assert!(elapsed.as_secs() < 5, "{elapsed:?}");
}
