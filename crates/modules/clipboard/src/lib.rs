//! Clipboard tool: searchable history popup, paste stack and encrypted LAN
//! sync between the user's own PCs. Each part has its own switch and costs
//! nothing while off.
//!
//! Architecture:
//! - Everything runs inside the runner. The clipboard listener is a
//!   message-only window on its own thread that exists only while history,
//!   sync or a paste stack needs it (`samtix_platform::clipboard_tool`).
//!   Copies are read and recorded on that thread, so a slow clipboard (busy,
//!   or Excel / Word rendering a big copy) never stalls the runner's UI
//!   thread; only the paste-stack indicator is updated back on the UI thread.
//! - The popup is a native Win32 window created on the hotkey and destroyed
//!   on close (a few milliseconds to show, nothing resident). A WebView popup
//!   would keep ~100+ MB alive or take hundreds of ms to start, and would
//!   need the history copied to another process.
//! - Privacy: content marked private by the copying app
//!   (`ExcludeClipboardContentFromMonitorProcessing`,
//!   `CanIncludeInClipboardHistory = 0`, `CanUploadToCloudClipboard = 0`) or
//!   copied from an excluded app is never read. Nothing about content is
//!   logged. A persisted history is DPAPI-encrypted.
//! - Pure logic (history, search, formats, protocol) is in
//!   `samtix-clipboard-core`.

pub mod capture;
pub mod rows;
pub mod store;
pub mod sync;

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, Weak};

use samtix_clipboard_core::Millis;
use samtix_clipboard_core::config::{
    self as cfg, Config, DEFAULT_HOTKEY, DEFAULT_STACK_HOTKEY, MAX_TOTAL_BYTES,
};
use samtix_clipboard_core::history::{Content, Entry, History, Limits, Origin};
use samtix_clipboard_core::proto::{Payload, PayloadLimits};
use samtix_clipboard_core::stack::PasteStack;
use samtix_core::hotkey::Hotkey;
use samtix_core::module::{HotkeyBinding, Module, ModuleContext, ModuleError, Os, Result};
use samtix_core::settings::SettingsStore;
use samtix_platform::WindowId;
use samtix_platform::clipboard_tool::{
    self as clip, ClipMeta, PopupAction, PopupOptions, StackKey,
};
use serde_json::Value;

use capture::Wanted;
use sync::{FileKeys, Ports, SyncService};

pub const ID: &str = "clipboard";
pub const ACTION_POPUP: &str = "popup";
pub const ACTION_STACK: &str = "stack";
/// Folder (under Downloads) for files received from a paired PC.
const INBOX: &str = "Samtix";

struct State {
    config: Config,
    dir: PathBuf,
    lang: String,
    history: History,
    writer: Option<store::Writer>,
    stack: Option<PasteStack>,
    sync: Option<SyncService>,
}

type Shared = Arc<Mutex<State>>;

#[derive(Default)]
pub struct Clipboard {
    shared: Option<Shared>,
}

impl std::fmt::Debug for Clipboard {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Clipboard")
            .field("enabled", &self.shared.is_some())
            .finish()
    }
}

impl Clipboard {
    pub fn new() -> Self {
        Self::default()
    }

    /// Put items into the history directly (benchmarks and demos; the
    /// real path is the clipboard listener).
    #[doc(hidden)]
    pub fn seed_history(&self, items: Vec<Content>) {
        if let Some(Ok(mut s)) = self.shared.as_ref().map(|s| s.lock()) {
            for c in items {
                s.remember(c, Origin::Local);
            }
        }
    }

    fn shared(&self) -> Result<&Shared> {
        self.shared
            .as_ref()
            .ok_or_else(|| ModuleError::Other("clipboard is not enabled".into()))
    }
}

fn lock(shared: &Mutex<State>) -> Result<MutexGuard<'_, State>> {
    shared
        .lock()
        .map_err(|_| ModuleError::Other("clipboard state poisoned".into()))
}

fn other(e: impl std::fmt::Display) -> ModuleError {
    ModuleError::Other(e.to_string())
}

pub(crate) fn now_ms() -> Millis {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_millis() as u64)
}

/// Total size of a history that lives only in memory (`persist` off). The
/// oldest unpinned items go first once it is reached.
pub(crate) const MAX_MEMORY_BYTES: usize = 24 * 1024 * 1024;

fn limits(c: &Config) -> Limits {
    let max_bytes = if c.persist {
        MAX_TOTAL_BYTES
    } else {
        // Never below one item of the largest allowed size, so a big
        // picture is not evicted the moment it is added.
        // (plus room for its thumbnail).
        MAX_MEMORY_BYTES.max(c.max_image_bytes() + 64 * 1024)
    };
    Limits {
        max_items: c.max_items,
        max_bytes,
        keep_days: c.keep_days,
    }
}

fn payload_limits(c: &Config) -> PayloadLimits {
    PayloadLimits {
        allow_images: c.sync_images,
        allow_files: c.sync_files,
        ..PayloadLimits::default()
    }
}

fn current_language(dir: &Path) -> Option<String> {
    SettingsStore::new(dir)
        .load_general()
        .ok()
        .map(|g| g.language)
}

/// Name other PCs see while pairing.
pub fn device_name(config: &Config) -> String {
    if !config.device_name.is_empty() {
        return config.device_name.clone();
    }
    std::env::var("COMPUTERNAME")
        .or_else(|_| std::env::var("HOSTNAME"))
        .unwrap_or_else(|_| "PC".into())
}

fn inbox_dir(config_dir: &Path) -> PathBuf {
    std::env::var_os("USERPROFILE")
        .map(PathBuf::from)
        .map(|h| h.join("Downloads"))
        .filter(|d| d.is_dir())
        .map_or_else(|| config_dir.join("clipboard-inbox"), |d| d.join(INBOX))
}

impl State {
    /// Remove these entries' image files from disk.
    fn forget(&self, gone: &[Entry]) {
        if let Some(w) = &self.writer {
            for e in gone {
                if matches!(e.content, Content::Image(_)) {
                    w.remove_image(e.id);
                }
            }
        }
    }

    fn save_index(&self) {
        if let Some(w) = &self.writer {
            w.save_index(self.history.entries());
        }
    }

    /// Store copied or received content in the history.
    fn remember(&mut self, content: Content, origin: Origin) {
        if !self.config.history_enabled {
            return;
        }
        let content = match content {
            Content::Text(mut t) if !self.config.store_rich_text => {
                t.html = None;
                t.rtf = None;
                Content::Text(t)
            }
            Content::Image(_) if !self.config.store_images => return,
            Content::Files(_) if !self.config.store_files => return,
            c => c,
        };
        let added = self
            .history
            .add(content, origin, now_ms(), limits(&self.config));
        self.forget(&added.evicted);
        if let Some(w) = &self.writer {
            if added.new
                && let Some(Content::Image(i)) = self.history.get(added.id).map(|e| &e.content)
            {
                w.save_image(added.id, Arc::clone(&i.png));
            }
            w.save_index(self.history.entries());
        }
    }

    fn expire(&mut self) {
        let mut gone = self.history.expire(now_ms(), self.config.keep_days);
        gone.extend(self.history.enforce(limits(&self.config)));
        if !gone.is_empty() {
            self.forget(&gone);
            self.save_index();
        }
    }

    /// Start or stop persistence to match the settings.
    fn apply_persist(&mut self) {
        let want = self.config.history_enabled && self.config.persist;
        let dir = store::dir_in(&self.dir);
        match (want, self.writer.is_some()) {
            (true, false) => match store::Writer::start(dir) {
                Ok(w) => {
                    for e in self.history.entries() {
                        if let Content::Image(i) = &e.content {
                            w.save_image(e.id, Arc::clone(&i.png));
                        }
                    }
                    w.save_index(self.history.entries());
                    self.writer = Some(w);
                }
                Err(e) => tracing::warn!("{ID}: cannot keep history on disk: {e}"),
            },
            (false, true) => {
                if let Some(w) = self.writer.take() {
                    w.finish();
                }
                store::wipe(&dir);
            }
            (false, false) => store::wipe(&dir),
            (true, true) => {}
        }
    }

    fn wanted(&self) -> Wanted {
        let c = &self.config;
        let stack = self.stack.is_some();
        Wanted {
            rich: c.store_rich_text || stack || c.sync_enabled,
            images: (c.history_enabled && c.store_images)
                || stack
                || (c.sync_enabled && c.sync_images),
            files: (c.history_enabled && c.store_files)
                || stack
                || (c.sync_enabled && c.sync_files),
            max_image_bytes: c.max_image_bytes(),
        }
    }

    fn listening_needed(&self) -> bool {
        self.config.needs_listener() || self.stack.is_some()
    }
}

// ---------------------------------------------------------------------------
// Clipboard changes
// ---------------------------------------------------------------------------

/// Whether a clipboard change may be read, from its metadata alone.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Read,
    /// Put there by Samtix (history paste, paste stack, sync).
    Ours,
    /// Marked private by the copying app.
    Private,
    /// Copied from an excluded app.
    Excluded,
}

fn screen(meta: &ClipMeta, config: &Config) -> Screen {
    if meta.ours {
        Screen::Ours
    } else if meta.is_private() {
        Screen::Private
    } else if config.is_excluded(&meta.owner_path) {
        Screen::Excluded
    } else {
        Screen::Read
    }
}

/// Runs on the clipboard watcher thread (not the UI thread).
fn on_clipboard_change(shared: &Shared) {
    let meta = match clip::clipboard_meta() {
        Ok(m) => m,
        Err(e) => {
            tracing::debug!("{ID}: clipboard busy: {e}");
            return;
        }
    };
    if meta.ours {
        return;
    }
    let (wanted, collecting) = {
        let Ok(s) = shared.lock() else { return };
        match screen(&meta, &s.config) {
            Screen::Read => {}
            Screen::Ours => return,
            Screen::Private => {
                tracing::debug!("{ID}: skipped a copy marked private by its app");
                return;
            }
            Screen::Excluded => {
                tracing::debug!("{ID}: skipped a copy from an excluded app");
                return;
            }
        }
        (s.wanted(), s.stack.is_some())
    };
    let Some(req) = capture::request(&meta, &wanted) else {
        return;
    };
    let data = match clip::read_clipboard(&req) {
        Ok(d) if !d.is_empty() => d,
        Ok(_) => return,
        Err(e) => {
            tracing::debug!("{ID}: cannot read clipboard: {e}");
            return;
        }
    };
    if req.image && !collecting {
        // Converting a big picture takes a moment: keep the watcher free
        // for the next copy.
        let weak = Arc::downgrade(shared);
        let _ = std::thread::Builder::new()
            .name("samtix-clipboard-image".into())
            .spawn(move || {
                if let (Some(content), Some(shared)) =
                    (capture::to_content(data, &wanted), weak.upgrade())
                {
                    deliver(&shared, content);
                }
            });
        return;
    }
    if let Some(content) = capture::to_content(data, &wanted) {
        deliver(shared, content);
        if collecting {
            // The indicator is a UI-thread window.
            let weak = Arc::downgrade(shared);
            let posted = clip::post_to_ui(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    show_stack(&shared);
                }
            }));
            if let Err(e) = posted {
                tracing::debug!("{ID}: indicator: {e}");
            }
        }
    }
}

/// A local copy: history, paste stack and paired PCs.
fn deliver(shared: &Shared, content: Content) {
    let Ok(mut s) = shared.lock() else { return };
    if let Some(stack) = &mut s.stack {
        stack.push(content.clone());
    }
    if s.config.sync_enabled
        && let Some(sync) = &s.sync
    {
        let limits = payload_limits(&s.config);
        if let Content::Files(_) = content {
            // Reading files can take a while: not under the lock.
            let tx = sync.sender();
            let c = content.clone();
            let _ = std::thread::Builder::new()
                .name("samtix-clipboard-files".into())
                .spawn(move || {
                    if let Some(p) = capture::to_payload(&c, &limits) {
                        let _ = tx.send(p);
                    }
                });
        } else if let Some(p) = capture::to_payload(&content, &limits) {
            sync.send(p);
        }
    }
    s.remember(content, Origin::Local);
}

/// An item from a paired PC (on a sync thread).
fn on_received(weak: &Weak<Mutex<State>>, from: String, payload: Payload) {
    let Some(shared) = weak.upgrade() else { return };
    let (inbox, max_image) = match shared.lock() {
        Ok(s) => (inbox_dir(&s.dir), s.config.max_image_bytes()),
        Err(_) => return,
    };
    let Some(content) = capture::from_payload(payload, &inbox, max_image) else {
        return;
    };
    tracing::info!("{ID}: received an item from a paired PC");
    if let Err(e) = clip::write_clipboard_later(capture::to_clip(&content, false)) {
        tracing::warn!("{ID}: cannot put the received item on the clipboard: {e}");
    }
    if let Ok(mut s) = shared.lock() {
        s.remember(content, Origin::Remote(from));
    }
}

// ---------------------------------------------------------------------------
// Popup
// ---------------------------------------------------------------------------

fn open_popup(shared: &Shared) -> Result<()> {
    if clip::popup_is_open() {
        clip::close_popup();
        return Ok(());
    }
    let target = clip::foreground_window();
    let anchor = clip::anchor_point();
    let lang = {
        let mut s = lock(shared)?;
        if !s.config.history_enabled {
            return Ok(());
        }
        s.expire();
        if let Some(l) = current_language(&s.dir) {
            s.lang = l;
        }
        s.lang.clone()
    };
    let text = rows::with_loc(&lang, rows::popup_text);
    let q_weak = Arc::downgrade(shared);
    let q_lang = lang.clone();
    let a_weak = Arc::downgrade(shared);
    clip::show_popup(PopupOptions {
        rtl: rows::is_rtl(&lang),
        dark: clip::system_dark(),
        text,
        target,
        anchor,
        query: Box::new(move |q| {
            let Some(shared) = q_weak.upgrade() else {
                return Vec::new();
            };
            let Ok(s) = shared.lock() else {
                return Vec::new();
            };
            let now = now_ms();
            rows::with_loc(&q_lang, |loc| {
                s.history
                    .search(q)
                    .into_iter()
                    .map(|e| rows::row(loc, e, now))
                    .collect()
            })
        }),
        on_action: Box::new(move |a| {
            if let Some(shared) = a_weak.upgrade()
                && let Err(e) = popup_action(&shared, a, target)
            {
                tracing::warn!("{ID}: {e}");
            }
        }),
    })
    .map_err(other)
}

fn popup_action(shared: &Shared, action: PopupAction, target: Option<WindowId>) -> Result<()> {
    match action {
        PopupAction::Paste { id, plain } => {
            let content = {
                let mut s = lock(shared)?;
                let Some(c) = s.history.get(id).map(|e| e.content.clone()) else {
                    return Ok(());
                };
                s.history.touch(id, now_ms());
                s.save_index();
                c
            };
            clip::write_clipboard(&capture::to_clip(&content, plain)).map_err(other)?;
            clip::paste_into(target).map_err(other)
        }
        PopupAction::SetPinned { id, pinned } => {
            let s = &mut *lock(shared)?;
            if s.history.set_pinned(id, pinned) {
                s.save_index();
            }
            Ok(())
        }
        PopupAction::Delete { id } => {
            let s = &mut *lock(shared)?;
            if let Some(e) = s.history.remove(id) {
                s.forget(std::slice::from_ref(&e));
                s.save_index();
            }
            Ok(())
        }
        PopupAction::ClearUnpinned => {
            let s = &mut *lock(shared)?;
            let gone = s.history.clear_unpinned();
            s.forget(&gone);
            s.save_index();
            Ok(())
        }
    }
}

// ---------------------------------------------------------------------------
// Paste stack
// ---------------------------------------------------------------------------

fn show_stack(shared: &Shared) {
    let Ok(s) = shared.lock() else { return };
    let Some(stack) = &s.stack else { return };
    let (left, pasted) = (stack.len(), stack.pasted());
    let lang = current_language(&s.dir).unwrap_or_else(|| s.lang.clone());
    drop(s);
    let text = rows::with_loc(&lang, |l| rows::stack_text(l, left, pasted));
    if let Err(e) = clip::show_indicator(&text, rows::is_rtl(&lang), clip::system_dark()) {
        tracing::debug!("{ID}: indicator: {e}");
    }
}

fn toggle_stack(shared: &Shared) -> Result<()> {
    let active = lock(shared)?.stack.is_some();
    if active {
        end_stack(shared);
        return Ok(());
    }
    {
        let mut s = lock(shared)?;
        if !s.config.stack_enabled {
            return Ok(());
        }
        s.stack = Some(PasteStack::new(s.config.stack_order));
    }
    let weak = Arc::downgrade(shared);
    let grabbed = clip::grab_stack_keys(Box::new(move |key| {
        if let Some(shared) = weak.upgrade() {
            on_stack_key(&shared, key);
        }
    }));
    if let Err(e) = grabbed {
        lock(shared)?.stack = None;
        return Err(other(e));
    }
    apply_listener(shared)?;
    tracing::info!("{ID}: paste stack started");
    show_stack(shared);
    Ok(())
}

fn on_stack_key(shared: &Shared, key: StackKey) {
    match key {
        StackKey::Escape => end_stack(shared),
        StackKey::Paste => {
            let (item, done) = {
                let Ok(mut s) = shared.lock() else { return };
                let Some(stack) = &mut s.stack else { return };
                let item = stack.next_item();
                (item, stack.is_empty() && stack.pasted() > 0)
            };
            if let Some(c) = item
                && let Err(e) = clip::write_clipboard(&capture::to_clip(&c, false))
            {
                tracing::warn!("{ID}: paste stack: {e}");
            }
            // The key is passed on to the app right after this returns.
            if done {
                end_stack(shared);
            } else {
                show_stack(shared);
            }
        }
    }
}

fn end_stack(shared: &Shared) {
    let had = shared
        .lock()
        .map(|mut s| s.stack.take().is_some())
        .unwrap_or(false);
    clip::release_stack_keys();
    clip::hide_indicator();
    if had {
        tracing::info!("{ID}: paste stack ended");
    }
    if let Err(e) = apply_listener(shared) {
        tracing::warn!("{ID}: {e}");
    }
}

// ---------------------------------------------------------------------------
// Listener and sync lifecycle
// ---------------------------------------------------------------------------

fn apply_listener(shared: &Shared) -> Result<()> {
    let needed = lock(shared)?.listening_needed();
    match (needed, clip::is_watching()) {
        (true, false) => {
            let weak = Arc::downgrade(shared);
            clip::start_watching(Box::new(move || {
                if let Some(shared) = weak.upgrade() {
                    on_clipboard_change(&shared);
                }
            }))
            .map_err(other)?;
            tracing::info!("{ID}: watching the clipboard");
        }
        (false, true) => {
            clip::stop_watching();
            tracing::info!("{ID}: stopped watching the clipboard");
        }
        _ => {}
    }
    Ok(())
}

fn apply_sync(shared: &Shared) {
    let (want, dir, limits, running) = match shared.lock() {
        Ok(s) => (
            s.config.sync_enabled,
            s.dir.clone(),
            payload_limits(&s.config),
            s.sync.is_some(),
        ),
        Err(_) => return,
    };
    match (want, running) {
        (true, false) => {
            let weak = Arc::downgrade(shared);
            let started = SyncService::start(
                Arc::new(FileKeys::new(&dir)),
                limits,
                Ports::default(),
                Arc::new(move |from, payload| on_received(&weak, from, payload)),
            );
            match started {
                Ok(svc) => {
                    if let Ok(mut s) = shared.lock() {
                        s.sync = Some(svc);
                    }
                }
                Err(e) => tracing::warn!("{ID}: cannot start sync: {e}"),
            }
        }
        (false, true) => {
            // Stop outside the lock: the sync threads may be waiting for it.
            let svc = shared.lock().ok().and_then(|mut s| s.sync.take());
            if let Some(svc) = svc {
                svc.stop();
            }
        }
        (true, true) => {
            if let Ok(s) = shared.lock()
                && let Some(svc) = &s.sync
            {
                svc.set_limits(limits);
            }
        }
        (false, false) => {}
    }
}

fn hotkey(settings: &Value, key: &str, default: &str) -> Option<Hotkey> {
    settings
        .get(key)
        .and_then(Value::as_str)
        .and_then(|s| s.parse().ok())
        .or_else(|| default.parse().ok())
}

impl Module for Clipboard {
    fn id(&self) -> &'static str {
        ID
    }

    fn default_settings(&self) -> Value {
        cfg::default_settings()
    }

    fn enable(&mut self, ctx: &ModuleContext, settings: &Value) -> Result<()> {
        let config = Config::from_settings(settings);
        let mut history = History::new();
        if config.history_enabled && config.persist {
            history = History::from_entries(store::load(&store::dir_in(&ctx.config_dir)));
        }
        let mut state = State {
            config,
            dir: ctx.config_dir.clone(),
            lang: ctx.language.clone(),
            history,
            writer: None,
            stack: None,
            sync: None,
        };
        state.apply_persist();
        state.expire();
        let shared = Arc::new(Mutex::new(state));
        self.shared = Some(Arc::clone(&shared));
        apply_listener(&shared)?;
        apply_sync(&shared);
        Ok(())
    }

    fn disable(&mut self) -> Result<()> {
        let Some(shared) = self.shared.take() else {
            return Ok(());
        };
        end_stack(&shared);
        if clip::popup_is_open() {
            clip::close_popup();
        }
        clip::stop_watching();
        let (sync, writer) = match shared.lock() {
            Ok(mut s) => (s.sync.take(), s.writer.take()),
            Err(_) => (None, None),
        };
        if let Some(svc) = sync {
            svc.stop();
        }
        if let Some(w) = writer {
            w.finish();
        }
        Ok(())
    }

    fn on_settings_changed(&mut self, settings: &Value) -> Result<()> {
        let Some(shared) = self.shared.clone() else {
            return Ok(());
        };
        let config = Config::from_settings(settings);
        let end = {
            let mut s = lock(&shared)?;
            if !config.history_enabled && s.config.history_enabled {
                // History turned off: forget it.
                let gone: Vec<Entry> = s.history.entries().to_vec();
                s.forget(&gone);
                s.history = History::new();
            }
            let order = config.stack_order;
            s.config = config;
            if let Some(stack) = &mut s.stack {
                stack.set_order(order);
            }
            s.apply_persist();
            s.expire();
            s.stack.is_some() && !s.config.stack_enabled
        };
        if end {
            end_stack(&shared);
        }
        apply_listener(&shared)?;
        apply_sync(&shared);
        Ok(())
    }

    fn on_hotkey(&mut self, action: &str) -> Result<()> {
        let shared = Arc::clone(self.shared()?);
        match action {
            ACTION_POPUP => open_popup(&shared),
            ACTION_STACK => toggle_stack(&shared),
            other => Err(ModuleError::Other(format!("unknown action `{other}`"))),
        }
    }

    fn supported_on(&self) -> &'static [Os] {
        &[Os::Windows]
    }

    fn hotkeys(&self, settings: &Value) -> Vec<HotkeyBinding> {
        let c = Config::from_settings(settings);
        let mut out = Vec::new();
        if c.history_enabled
            && let Some(hotkey) = hotkey(settings, "hotkey", DEFAULT_HOTKEY)
        {
            out.push(HotkeyBinding::new(ACTION_POPUP, hotkey));
        }
        if c.stack_enabled
            && let Some(hotkey) = hotkey(settings, "stack_hotkey", DEFAULT_STACK_HOTKEY)
        {
            out.push(HotkeyBinding::new(ACTION_STACK, hotkey));
        }
        out
    }
}

#[cfg(test)]
mod tests;
