//! Drop Shelf primitives: the floating shelf window and the shake watcher.
//!
//! The window runs on a thread of its own that exists only while the shelf
//! is on screen (OLE drag and drop needs a single-threaded apartment, and
//! dragging out runs a modal loop that must not block the runner's hotkeys).
//! The shake watcher is a low-level mouse hook on another small thread that
//! exists only while shake-to-open is on.
//!
//! Policy (what is kept, when items leave, cleanup, texts) belongs to the
//! module: the window reports [`ShelfEvent`]s and shows the [`ShelfView`] it
//! is given.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};

pub use samtix_drop_shelf_core::Sensitivity;
use samtix_drop_shelf_core::naming;

use crate::{Point, Rect, Result};

/// Localized texts of the shelf window.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShelfTexts {
    pub title: String,
    /// Shown while the shelf is empty.
    pub empty: String,
    /// Shown while something is dragged over the shelf.
    pub drop_here: String,
    /// Tooltip-like labels (screen readers and hover).
    pub clear: String,
    pub close: String,
    pub drag_all: String,
    pub remove: String,
    /// Fallback file names for dropped text, links, images and files.
    pub text_name: String,
    pub link_name: String,
    pub image_name: String,
    pub file_name: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShelfOptions {
    pub rtl: bool,
    pub texts: ShelfTexts,
    /// Where things that are not files yet are written (created on demand).
    pub store_dir: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ShelfEntry {
    pub id: u64,
    pub path: PathBuf,
}

/// What the shelf shows.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct ShelfView {
    pub entries: Vec<ShelfEntry>,
    /// "3 items", already localized.
    pub count_text: String,
}

/// Something dropped on the shelf.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Added {
    pub path: PathBuf,
    /// Written by the shelf into `store_dir` (not one of the user's files).
    pub stored: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ShelfEvent {
    /// Files or data were dropped on the shelf.
    Added(Vec<Added>),
    /// These items were dragged out and dropped somewhere (copy or link;
    /// the shelf never offers "move").
    DraggedOut(Vec<u64>),
    /// The user removed these items with their × button.
    Remove(Vec<u64>),
    /// The user pressed "Clear".
    Clear,
}

/// Receives the shelf's events, on the shelf thread.
pub type ShelfHandler = Arc<dyn Fn(ShelfEvent) + Send + Sync>;
/// Called (on the watcher thread) with the cursor position after a shake.
pub type ShakeHandler = Box<dyn Fn(Point) + Send>;

/// Show the shelf with `view` near `at` (or near the cursor), creating it if
/// needed. While it is open, `handler` receives its events.
pub fn open(
    options: ShelfOptions,
    view: ShelfView,
    at: Option<Point>,
    handler: ShelfHandler,
) -> Result<()> {
    imp::open(options, view, at, handler)
}

/// Replace what the open shelf shows. Does nothing when it is closed.
pub fn update(view: ShelfView) {
    imp::update(view);
}

/// Close the shelf window (its items are the module's to keep).
pub fn close() {
    imp::close();
}

pub fn is_open() -> bool {
    imp::is_open()
}

/// Whether the shelf is currently dragging its own items out.
pub fn dragging_out() -> bool {
    imp::dragging_out()
}

/// Watch for a shake of the mouse while something is dragged. Replaces a
/// running watcher.
/// With `require_drag`, only shakes during a real drag and drop count (not
/// while drawing or selecting with the button held).
pub fn start_shake_watch(
    sensitivity: Sensitivity,
    require_drag: bool,
    on_shake: ShakeHandler,
) -> Result<()> {
    imp::start_shake_watch(sensitivity, require_drag, on_shake)
}

pub fn stop_shake_watch() {
    imp::stop_shake_watch();
}

pub fn shake_watch_active() -> bool {
    imp::shake_watch_active()
}

/// Default shelf folder: `%LOCALAPPDATA%\Samtix\Drop Shelf` (the temp
/// folder when that is not set).
pub fn default_store_dir() -> PathBuf {
    std::env::var_os("LOCALAPPDATA")
        .filter(|v| !v.is_empty())
        .map_or_else(std::env::temp_dir, PathBuf::from)
        .join(samtix_core::brand::NAME_EN)
        .join("Drop Shelf")
}

/// Text shown for an item: its file name, or the whole path for a drive.
pub fn display_name(path: &Path) -> String {
    path.file_name().map_or_else(
        || path.to_string_lossy().into_owned(),
        |n| n.to_string_lossy().into_owned(),
    )
}

static ENTRY_SEQ: AtomicU64 = AtomicU64::new(0);

/// Create a fresh entry folder in `store` and return the path for a file
/// called `name` (already sanitized) inside it.
pub fn new_entry_file(store: &Path, name: &str) -> std::io::Result<PathBuf> {
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs());
    loop {
        let seq = ENTRY_SEQ.fetch_add(1, Ordering::Relaxed) + 1;
        let dir = store.join(naming::entry_name(now, seq));
        if dir.exists() {
            continue;
        }
        std::fs::create_dir_all(&dir)?;
        return Ok(dir.join(name));
    }
}

/// Write `bytes` as a new stored item called `name` (sanitized here).
pub fn store_bytes(
    store: &Path,
    name: &str,
    fallback: &str,
    bytes: &[u8],
) -> std::io::Result<PathBuf> {
    let path = new_entry_file(store, &naming::sanitize_file_name(name, fallback))?;
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// Store dropped text: a `.url` shortcut when it is a single web address,
/// otherwise a `.txt` file (UTF-8 with BOM, so Notepad and mail clients read
/// Arabic correctly).
pub fn store_text(store: &Path, text: &str, texts: &ShelfTexts) -> std::io::Result<PathBuf> {
    if naming::looks_like_url(text) {
        return store_url(store, text, texts);
    }
    let name = naming::text_file_name(text, &texts.text_name);
    let path = new_entry_file(store, &name)?;
    let mut bytes = vec![0xEF, 0xBB, 0xBF];
    bytes.extend_from_slice(text.as_bytes());
    std::fs::write(&path, bytes)?;
    Ok(path)
}

/// Store a web address as an Internet shortcut (`.url`).
pub fn store_url(store: &Path, url: &str, texts: &ShelfTexts) -> std::io::Result<PathBuf> {
    let name = naming::url_file_name(url, &texts.link_name);
    let path = new_entry_file(store, &name)?;
    std::fs::write(&path, naming::url_file_contents(url))?;
    Ok(path)
}

// ---------------------------------------------------------------------------
// Layout (pure, unit-tested)
// ---------------------------------------------------------------------------

/// Width of the shelf at 96 DPI.
pub const WIDTH: i32 = 280;
const PAD: i32 = 8;
const HEADER_H: i32 = 48;
const ROW_H: i32 = 36;
const EMPTY_H: i32 = 96;
const BUTTON: i32 = 28;
const HANDLE: i32 = 32;
const ICON: i32 = 24;
const REMOVE: i32 = 22;
/// Rows shown before the list scrolls.
pub const MAX_ROWS: usize = 6;

/// What is under a point of the shelf.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Hit {
    None,
    /// The "drag all" handle with the count badge.
    Handle,
    Clear,
    Close,
    /// Empty header space: moves the window.
    Caption,
    /// Row `index` (into all entries).
    Row(usize),
    RowRemove(usize),
    /// The drop area (empty shelf, or below the rows).
    List,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct RowRects {
    pub index: usize,
    pub row: Rect,
    pub icon: Rect,
    pub name: Rect,
    pub remove: Rect,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Layout {
    pub width: i32,
    pub height: i32,
    pub handle: Rect,
    pub clear: Rect,
    pub close: Rect,
    pub title: Rect,
    pub count: Rect,
    /// The list (or the empty drop area).
    pub list: Rect,
    pub rows: Vec<RowRects>,
    /// Index of the first visible row.
    pub first: usize,
    pub items: usize,
}

fn contains(r: Rect, p: Point) -> bool {
    p.x >= r.x && p.y >= r.y && p.x < r.x + r.width && p.y < r.y + r.height
}

fn mirror(r: Rect, width: i32, rtl: bool) -> Rect {
    if rtl {
        Rect {
            x: width - r.x - r.width,
            ..r
        }
    } else {
        r
    }
}

impl Layout {
    /// Layout for `items` entries at `dpi`, the list scrolled to `first`.
    pub fn new(dpi: u32, rtl: bool, items: usize, first: usize) -> Self {
        let s = |v: i32| crate::picker::scale(v, dpi);
        let width = s(WIDTH);
        let pad = s(PAD);
        let m = |r: Rect| mirror(r, width, rtl);
        let handle = Rect {
            x: pad,
            y: pad,
            width: s(HANDLE),
            height: s(HANDLE),
        };
        let close = Rect {
            x: width - pad - s(BUTTON),
            y: pad + (s(HANDLE) - s(BUTTON)) / 2,
            width: s(BUTTON),
            height: s(BUTTON),
        };
        let clear = Rect {
            x: close.x - s(4) - s(BUTTON),
            ..close
        };
        let text_x = handle.x + handle.width + s(10);
        let text_w = (clear.x - s(6) - text_x).max(s(20));
        let title = Rect {
            x: text_x,
            y: pad - s(1),
            width: text_w,
            height: s(18),
        };
        let count = Rect {
            x: text_x,
            y: title.y + title.height,
            width: text_w,
            height: s(16),
        };
        let visible = items.min(MAX_ROWS);
        let first = first.min(items.saturating_sub(visible));
        let list_h = if items == 0 {
            s(EMPTY_H)
        } else {
            s(ROW_H) * visible as i32
        };
        let list = Rect {
            x: pad,
            y: s(HEADER_H),
            width: width - 2 * pad,
            height: list_h,
        };
        let rows = (first..first + visible)
            .enumerate()
            .map(|(slot, index)| {
                let row = Rect {
                    x: list.x,
                    y: list.y + s(ROW_H) * slot as i32,
                    width: list.width,
                    height: s(ROW_H),
                };
                let icon = Rect {
                    x: row.x + s(6),
                    y: row.y + (row.height - s(ICON)) / 2,
                    width: s(ICON),
                    height: s(ICON),
                };
                let remove = Rect {
                    x: row.x + row.width - s(6) - s(REMOVE),
                    y: row.y + (row.height - s(REMOVE)) / 2,
                    width: s(REMOVE),
                    height: s(REMOVE),
                };
                let name = Rect {
                    x: icon.x + icon.width + s(8),
                    y: row.y,
                    width: (remove.x - s(4) - (icon.x + icon.width + s(8))).max(1),
                    height: row.height,
                };
                RowRects {
                    index,
                    row: m(row),
                    icon: m(icon),
                    name: m(name),
                    remove: m(remove),
                }
            })
            .collect();
        Self {
            width,
            height: list.y + list.height + pad,
            handle: m(handle),
            clear: m(clear),
            close: m(close),
            title: m(title),
            count: m(count),
            list: m(list),
            rows,
            first,
            items,
        }
    }

    /// What is at `p` (client coordinates).
    pub fn hit(&self, p: Point) -> Hit {
        if contains(self.close, p) {
            return Hit::Close;
        }
        if contains(self.clear, p) {
            return if self.items > 0 {
                Hit::Clear
            } else {
                Hit::Caption
            };
        }
        if contains(self.handle, p) {
            return if self.items > 0 {
                Hit::Handle
            } else {
                Hit::Caption
            };
        }
        for r in &self.rows {
            if contains(r.remove, p) {
                return Hit::RowRemove(r.index);
            }
            if contains(r.row, p) {
                return Hit::Row(r.index);
            }
        }
        if contains(self.list, p) {
            return Hit::List;
        }
        if p.y >= 0 && p.y < self.list.y && p.x >= 0 && p.x < self.width {
            return Hit::Caption;
        }
        Hit::None
    }

    /// The first row index after scrolling by `rows` (positive = down).
    pub fn scrolled(&self, rows: i32) -> usize {
        let max = self.items.saturating_sub(MAX_ROWS) as i64;
        (self.first as i64 + i64::from(rows)).clamp(0, max) as usize
    }
}

/// Where to put a shelf of `size` next to `cursor` inside `work`: just to
/// the right of the cursor (left of it when there is no room), vertically
/// centered on it, always fully inside the work area.
pub fn place(cursor: Point, size: (i32, i32), work: Rect, gap: i32) -> Point {
    let (w, h) = size;
    let right = cursor.x + gap;
    let x = if right + w <= work.x + work.width {
        right
    } else {
        cursor.x - gap - w
    };
    let y = cursor.y - h / 3;
    let clamp = |v: i32, lo: i32, len: i32, size: i32| v.min(lo + len - size).max(lo);
    Point {
        x: clamp(x, work.x, work.width, w),
        y: clamp(y, work.y, work.height, h),
    }
}

#[cfg(windows)]
use crate::windows::drop_shelf as imp;

#[cfg(not(windows))]
mod imp {
    //! Not implemented on this OS yet.
    use super::{Sensitivity, ShakeHandler, ShelfHandler, ShelfOptions, ShelfView};
    use crate::{PlatformError, Point, Result};

    pub fn open(
        _options: ShelfOptions,
        _view: ShelfView,
        _at: Option<Point>,
        _handler: ShelfHandler,
    ) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn update(_view: ShelfView) {}
    pub fn close() {}
    pub fn is_open() -> bool {
        false
    }
    pub fn dragging_out() -> bool {
        false
    }
    pub fn start_shake_watch(
        _sensitivity: Sensitivity,
        _require_drag: bool,
        _on_shake: ShakeHandler,
    ) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn stop_shake_watch() {}
    pub fn shake_watch_active() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_grows_with_items_and_caps() {
        let empty = Layout::new(96, false, 0, 0);
        assert_eq!(empty.width, WIDTH);
        assert_eq!(empty.list.height, EMPTY_H);
        let two = Layout::new(96, false, 2, 0);
        assert_eq!(two.rows.len(), 2);
        assert_eq!(two.list.height, 2 * ROW_H);
        let many = Layout::new(96, false, 20, 0);
        assert_eq!(many.rows.len(), MAX_ROWS);
        assert_eq!(many.height, HEADER_H + MAX_ROWS as i32 * ROW_H + PAD);
        let big = Layout::new(192, false, 20, 0);
        assert_eq!(big.width, 2 * WIDTH);
    }

    #[test]
    fn hit_testing() {
        let l = Layout::new(96, false, 3, 0);
        let center = |r: Rect| Point {
            x: r.x + r.width / 2,
            y: r.y + r.height / 2,
        };
        assert_eq!(l.hit(center(l.close)), Hit::Close);
        assert_eq!(l.hit(center(l.clear)), Hit::Clear);
        assert_eq!(l.hit(center(l.handle)), Hit::Handle);
        assert_eq!(l.hit(center(l.title)), Hit::Caption);
        assert_eq!(l.hit(center(l.rows[1].name)), Hit::Row(1));
        assert_eq!(l.hit(center(l.rows[2].remove)), Hit::RowRemove(2));
        assert_eq!(l.hit(Point { x: -5, y: 10 }), Hit::None);
        // Nothing to drag or clear on an empty shelf.
        let e = Layout::new(96, false, 0, 0);
        assert_eq!(e.hit(center(e.handle)), Hit::Caption);
        assert_eq!(e.hit(center(e.clear)), Hit::Caption);
        assert_eq!(e.hit(center(e.list)), Hit::List);
    }

    #[test]
    fn rtl_mirrors_the_layout() {
        let l = Layout::new(96, false, 2, 0);
        let r = Layout::new(96, true, 2, 0);
        assert_eq!(r.handle.x, l.width - l.handle.x - l.handle.width);
        assert!(r.close.x < r.handle.x, "close button on the left in RTL");
        assert!(r.rows[0].icon.x > r.rows[0].name.x);
        let center = |r: Rect| Point {
            x: r.x + r.width / 2,
            y: r.y + r.height / 2,
        };
        assert_eq!(r.hit(center(r.close)), Hit::Close);
        assert_eq!(r.hit(center(r.rows[0].remove)), Hit::RowRemove(0));
    }

    #[test]
    fn scrolling() {
        let l = Layout::new(96, false, 10, 0);
        assert_eq!(l.scrolled(-3), 0);
        assert_eq!(l.scrolled(2), 2);
        assert_eq!(l.scrolled(50), 4);
        let l = Layout::new(96, false, 10, 4);
        assert_eq!(l.rows[0].index, 4);
        assert_eq!(l.rows.last().map(|r| r.index), Some(9));
        // A stale scroll position is pulled back.
        let l = Layout::new(96, false, 3, 7);
        assert_eq!(l.first, 0);
    }

    #[test]
    fn placement() {
        let work = Rect {
            x: 0,
            y: 0,
            width: 1920,
            height: 1040,
        };
        let p = place(Point { x: 500, y: 500 }, (280, 300), work, 16);
        assert_eq!(p, Point { x: 516, y: 400 });
        // No room on the right: left of the cursor.
        let p = place(Point { x: 1800, y: 500 }, (280, 300), work, 16);
        assert_eq!(p.x, 1800 - 16 - 280);
        // Near the top and bottom: kept inside.
        assert_eq!(place(Point { x: 10, y: 5 }, (280, 300), work, 16).y, 0);
        assert_eq!(place(Point { x: 10, y: 1030 }, (280, 300), work, 16).y, 740);
    }

    #[test]
    fn storing_text_and_links() {
        let dir = std::env::temp_dir().join(format!("samtix-shelf-test-{}", std::process::id()));
        let texts = ShelfTexts {
            text_name: "Text".into(),
            link_name: "Link".into(),
            ..ShelfTexts::default()
        };
        let p = store_text(&dir, "مرحبا\nworld", &texts).expect("text");
        assert_eq!(p.file_name().and_then(|n| n.to_str()), Some("مرحبا.txt"));
        let bytes = std::fs::read(&p).expect("read");
        assert_eq!(&bytes[..3], &[0xEF, 0xBB, 0xBF]);
        let u = store_text(&dir, "https://example.com/x", &texts).expect("url");
        assert_eq!(u.extension().and_then(|e| e.to_str()), Some("url"));
        let b = store_bytes(&dir, "../../a.png", "Image", b"png").expect("bytes");
        assert!(b.starts_with(&dir));
        assert_eq!(b.file_name().and_then(|n| n.to_str()), Some("a.png"));
        // Every stored thing has its own entry folder.
        let entries: Vec<_> = std::fs::read_dir(&dir).expect("dir").flatten().collect();
        assert_eq!(entries.len(), 3);
        for e in entries {
            let name = e.file_name().to_string_lossy().into_owned();
            assert!(
                samtix_drop_shelf_core::cleanup::is_shelf_entry(&name),
                "{name}"
            );
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn default_folder() {
        assert!(default_store_dir().ends_with(Path::new("Samtix").join("Drop Shelf")));
        assert_eq!(display_name(Path::new("a/b/c.txt")), "c.txt");
    }
}
