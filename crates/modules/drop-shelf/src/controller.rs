//! The shelf's state and policy: the item list, what happens on each
//! window event, persistence and cleanup. Window events arrive on the shelf
//! thread, shakes on the watcher thread and hotkeys on the runner's UI
//! thread, so the state sits behind a mutex and nothing slow runs under it
//! (copies and delayed cleanup go to short-lived worker threads).

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use samtix_core::i18n::{Direction, Localizer};
use samtix_drop_shelf_core::cleanup::{self, CleanupRule, DirEntry, GRACE_SECS};
use samtix_drop_shelf_core::{DropShelfConfig, Item, Shelf};
use samtix_platform::Point;
use samtix_platform::drop_shelf::{
    self as ui, Added, ShelfEntry, ShelfEvent, ShelfOptions, ShelfTexts, ShelfView,
};

use crate::ID;

fn now() -> u64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |d| d.as_secs())
}

/// Where the shelf keeps what it writes: the chosen folder, or
/// `<portable>\data\Drop Shelf` in portable mode, the package folder in the
/// Store build (other apps must be able to open the files), or
/// `%LOCALAPPDATA%\Samtix\Drop Shelf`.
pub fn store_dir(config: &DropShelfConfig, config_dir: &Path) -> PathBuf {
    if !config.folder.is_empty() {
        return PathBuf::from(&config.folder);
    }
    let portable = std::env::current_exe()
        .ok()
        .and_then(|e| e.parent().and_then(samtix_platform::portable_data_dir));
    if portable.is_some() || samtix_platform::store::is_store() {
        return config_dir.join("Drop Shelf");
    }
    ui::default_store_dir()
}

struct Inner {
    config: DropShelfConfig,
    language: String,
    store: PathBuf,
    items_file: Option<PathBuf>,
    shelf: Shelf,
    config_dir: Option<PathBuf>,
}

pub struct Controller {
    inner: Mutex<Inner>,
    me: Weak<Controller>,
}

impl Controller {
    /// A controller for settings in `config_dir`; items are loaded from
    /// `<config_dir>\drop-shelf\items.json` when the config remembers them.
    pub fn new(config: DropShelfConfig, language: String, config_dir: &Path) -> Arc<Self> {
        let items_file = Some(config_dir.join("drop-shelf").join("items.json"));
        let store = store_dir(&config, config_dir);
        let shelf = match (&items_file, config.remember_items) {
            (Some(f), true) => std::fs::read_to_string(f)
                .map(|s| Shelf::from_json(&s))
                .unwrap_or_default(),
            _ => Shelf::new(),
        };
        let config_dir = Some(config_dir.to_path_buf());
        Arc::new_cyclic(|me| Self {
            inner: Mutex::new(Inner {
                config,
                language,
                store,
                items_file,
                shelf,
                config_dir,
            }),
            me: me.clone(),
        })
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner
            .lock()
            .unwrap_or_else(std::sync::PoisonError::into_inner)
    }

    /// Module enabled: prune, clean up old entries, start the watcher.
    pub fn start(&self) {
        self.prune_in_background();
        self.cleanup_in_background(false);
        self.sync_watcher();
    }

    /// Take items whose file is gone off the shelf. The existence checks run
    /// without the lock: an item on an offline network share can take many
    /// seconds to answer. Returns whether anything was removed.
    fn prune_missing(&self) -> bool {
        let snapshot = self.lock().shelf.snapshot();
        let missing: Vec<(u64, PathBuf)> =
            snapshot.into_iter().filter(|(_, p)| !p.exists()).collect();
        if missing.is_empty() {
            return false;
        }
        let i = &mut *self.lock();
        if i.shelf.remove_missing(&missing).is_empty() {
            return false;
        }
        Self::persist(i);
        self.refresh(i);
        true
    }

    /// [`Self::prune_missing`] on a worker thread (never on the runner's).
    fn prune_in_background(&self) {
        let me = self.me.clone();
        let spawned = std::thread::Builder::new()
            .name("samtix-shelf-prune".into())
            .spawn(move || {
                if let Some(c) = me.upgrade() {
                    c.prune_missing();
                }
            });
        if let Err(e) = spawned {
            tracing::warn!(module = ID, "cannot check the shelf items: {e}");
        }
    }

    /// Module disabled (or the runner exits).
    pub fn stop(&self) {
        ui::stop_shake_watch();
        ui::close();
        Self::persist(&self.lock());
    }

    pub fn reconfigure(&self, config: DropShelfConfig) {
        {
            let mut i = self.lock();
            let changed_folder = config.folder != i.config.folder;
            if !config.remember_items
                && let Some(f) = &i.items_file
            {
                let _ = std::fs::remove_file(f);
            }
            i.config = config;
            if changed_folder {
                let dir = i.config_dir.clone().unwrap_or_default();
                i.store = store_dir(&i.config, &dir);
            }
            Self::persist(&i);
        }
        self.sync_watcher();
        if ui::is_open() {
            self.open(None);
        }
    }

    fn sync_watcher(&self) {
        let (on, sensitivity, require) = {
            let i = self.lock();
            (
                i.config.shake_enabled,
                i.config.shake_sensitivity,
                i.config.shake_require_drag,
            )
        };
        if !on {
            ui::stop_shake_watch();
            return;
        }
        let me = self.me.clone();
        let started = ui::start_shake_watch(
            sensitivity,
            require,
            Box::new(move |p| {
                if let Some(c) = me.upgrade() {
                    c.open(Some(p));
                }
            }),
        );
        if let Err(e) = started {
            tracing::warn!(module = ID, "shake to open is unavailable: {e}");
        }
    }

    /// The parked items (for tests and diagnostics).
    pub fn items(&self) -> Vec<Item> {
        self.lock().shelf.items().to_vec()
    }

    pub fn store(&self) -> PathBuf {
        self.lock().store.clone()
    }

    fn texts(loc: &Localizer) -> ShelfTexts {
        ShelfTexts {
            title: loc.t("module-drop_shelf"),
            empty: loc.t("ds-empty"),
            drop_here: loc.t("ds-drop-here"),
            clear: loc.t("ds-clear"),
            close: loc.t("ds-close"),
            drag_all: loc.t("ds-drag-all"),
            remove: loc.t("ds-remove"),
            text_name: loc.t("ds-name-text"),
            link_name: loc.t("ds-name-link"),
            image_name: loc.t("ds-name-image"),
            file_name: loc.t("ds-name-file"),
        }
    }

    fn view(i: &Inner, loc: &Localizer) -> ShelfView {
        let n = i.shelf.len();
        ShelfView {
            entries: i
                .shelf
                .items()
                .iter()
                .map(|it| ShelfEntry {
                    id: it.id,
                    path: it.path.clone(),
                })
                .collect(),
            count_text: loc.t_count("ds-count", "n", n as i64),
        }
    }

    /// Show the shelf near `at` (a shake) or near the cursor (shortcut,
    /// tray).
    pub fn open(&self, at: Option<Point>) {
        // Shown right away; items whose file is gone leave a moment later.
        self.prune_in_background();
        let (options, view) = {
            let i = self.lock();
            let loc = Localizer::new(&i.language);
            let options = ShelfOptions {
                rtl: loc.direction() == Direction::Rtl,
                texts: Self::texts(&loc),
                store_dir: i.store.clone(),
            };
            (options, Self::view(&i, &loc))
        };
        let me = self.me.clone();
        let handler = Arc::new(move |ev: ShelfEvent| {
            if let Some(c) = me.upgrade() {
                c.handle(ev);
            }
        });
        if let Err(e) = ui::open(options, view, at, handler) {
            tracing::warn!(module = ID, "cannot open the shelf: {e}");
        }
    }

    fn persist(i: &Inner) {
        let Some(f) = &i.items_file else { return };
        if !i.config.remember_items {
            return;
        }
        if let Some(dir) = f.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        if let Err(e) = std::fs::write(f, i.shelf.to_json()) {
            tracing::warn!(module = ID, "cannot save the shelf items: {e}");
        }
    }

    fn refresh(&self, i: &Inner) {
        let loc = Localizer::new(&i.language);
        ui::update(Self::view(i, &loc));
    }

    /// React to the shelf window.
    pub fn handle(&self, ev: ShelfEvent) {
        match ev {
            ShelfEvent::Added(added) => self.add(added),
            ShelfEvent::DraggedOut(ids) => {
                let remove = self.lock().config.remove_after_drag_out;
                if remove {
                    self.remove(Some(&ids));
                }
            }
            ShelfEvent::Remove(ids) => self.remove(Some(&ids)),
            ShelfEvent::Clear => self.remove(None),
        }
    }

    fn add(&self, added: Vec<Added>) {
        let mut copies = Vec::new();
        {
            let mut i = self.lock();
            let t = now();
            for a in added {
                let copy = !a.stored && i.config.copy_files;
                if let Some(id) = i.shelf.add(a.path.clone(), a.stored, t)
                    && copy
                {
                    copies.push((id, a.path));
                }
            }
            Self::persist(&i);
            self.refresh(&i);
        }
        if !copies.is_empty() {
            let me = self.me.clone();
            let store = self.store();
            let _ = std::thread::Builder::new()
                .name("samtix-shelf-copy".into())
                .spawn(move || {
                    for (id, path) in copies {
                        match copy_into_store(&path, &store) {
                            Ok(copy) => {
                                if let Some(c) = me.upgrade() {
                                    let mut i = c.lock();
                                    i.shelf.replace_path(id, copy, true);
                                    Self::persist(&i);
                                    c.refresh(&i);
                                }
                            }
                            Err(e) => tracing::warn!(
                                module = ID,
                                "cannot copy {} to the shelf: {e}",
                                path.display()
                            ),
                        }
                    }
                });
        }
    }

    /// Take `ids` (or everything) off the shelf.
    fn remove(&self, ids: Option<&[u64]>) {
        let (stored_left, empty, close, clean) = {
            let mut i = self.lock();
            let gone = match ids {
                Some(ids) => i.shelf.remove(ids),
                None => i.shelf.clear(),
            };
            Self::persist(&i);
            let empty = i.shelf.is_empty();
            if !(empty && i.config.close_when_empty) {
                self.refresh(&i);
            }
            (
                gone.iter().any(|g| g.stored),
                empty,
                i.config.close_when_empty,
                i.config.clean_on_clear,
            )
        };
        if empty && close {
            ui::close();
        }
        if stored_left && clean {
            self.cleanup_in_background(true);
        }
    }

    /// Run the cleanup rules on a worker thread; with `orphans`, after the
    /// grace period, also delete entries no item refers to any more.
    fn cleanup_in_background(&self, orphans: bool) {
        let me = self.me.clone();
        let _ = std::thread::Builder::new()
            .name("samtix-shelf-cleanup".into())
            .spawn(move || {
                if orphans {
                    std::thread::sleep(Duration::from_secs(GRACE_SECS + 1));
                }
                if let Some(c) = me.upgrade() {
                    c.cleanup_now(orphans);
                }
            });
    }

    /// Apply the cleanup rules now. Returns the deleted entry names.
    pub fn cleanup_now(&self, orphans: bool) -> Vec<String> {
        let (store, rule, referenced) = {
            let i = self.lock();
            let rule = CleanupRule {
                max_age_secs: i.config.max_age_secs(),
                unreferenced_after_secs: (orphans && i.config.clean_on_clear).then_some(GRACE_SECS),
            };
            let referenced: BTreeSet<String> = i
                .shelf
                .items()
                .iter()
                .filter(|it| it.stored)
                .filter_map(|it| cleanup::entry_of(&i.store, &it.path))
                .collect();
            (i.store.clone(), rule, referenced)
        };
        if rule == CleanupRule::default() {
            return Vec::new();
        }
        let Ok(dir) = std::fs::read_dir(&store) else {
            return Vec::new();
        };
        let entries: Vec<DirEntry> = dir
            .flatten()
            .filter_map(|e| {
                let name = e.file_name().to_string_lossy().into_owned();
                let meta = e.metadata().ok()?;
                if !meta.is_dir() {
                    return None;
                }
                let age = meta
                    .modified()
                    .ok()
                    .and_then(|m| SystemTime::now().duration_since(m).ok())
                    .map_or(0, |d| d.as_secs());
                Some(DirEntry {
                    name,
                    age_secs: age,
                })
            })
            .collect();
        let doomed = cleanup::plan(&entries, &referenced, rule);
        for name in &doomed {
            if let Err(e) = std::fs::remove_dir_all(store.join(name)) {
                tracing::warn!(module = ID, "cannot remove {name}: {e}");
            }
        }
        if !doomed.is_empty() {
            self.prune_missing();
        }
        doomed
    }
}

/// Copy a file or folder into a new entry of the shelf folder.
fn copy_into_store(src: &Path, store: &Path) -> std::io::Result<PathBuf> {
    let name = ui::display_name(src);
    let clean = samtix_drop_shelf_core::naming::sanitize_file_name(&name, "File");
    let dst = ui::new_entry_file(store, &clean)?;
    copy_tree(src, &dst)?;
    Ok(dst)
}

fn copy_tree(src: &Path, dst: &Path) -> std::io::Result<()> {
    let meta = std::fs::symlink_metadata(src)?;
    if meta.is_dir() {
        std::fs::create_dir_all(dst)?;
        for e in std::fs::read_dir(src)? {
            let e = e?;
            copy_tree(&e.path(), &dst.join(e.file_name()))?;
        }
        Ok(())
    } else {
        std::fs::copy(src, dst).map(drop)
    }
}
