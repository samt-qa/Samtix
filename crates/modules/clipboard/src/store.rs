//! "Keep history after restart": the history on disk, every file encrypted
//! with DPAPI for the current Windows user (`<config>/clipboard/`).
//!
//! Writes happen on a background thread so a big copy never stalls the
//! runner's UI thread; consecutive index updates are coalesced. The folder
//! is deleted when the option is turned off.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::JoinHandle;

use samtix_clipboard_core::config::MAX_IMAGE_PIXELS;
use samtix_clipboard_core::history::Entry;
use samtix_clipboard_core::persist;
use samtix_platform::clipboard_tool::secret;

pub const DIR: &str = "clipboard";
const INDEX: &str = "index.bin";

pub fn dir_in(config_dir: &Path) -> PathBuf {
    config_dir.join(DIR)
}

fn read_secret(path: &Path) -> Option<Vec<u8>> {
    let bytes = std::fs::read(path).ok()?;
    match secret::unprotect(&bytes) {
        Ok(b) => Some(b),
        Err(e) => {
            tracing::warn!("clipboard: cannot decrypt {}: {e}", path.display());
            None
        }
    }
}

fn write_secret(path: &Path, data: &[u8]) -> std::io::Result<()> {
    let enc = secret::protect(data).map_err(std::io::Error::other)?;
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, enc)?;
    std::fs::rename(&tmp, path)
}

/// Load a persisted history (empty if there is none or it cannot be read).
pub fn load(dir: &Path) -> Vec<Entry> {
    let Some(index) = read_secret(&dir.join(INDEX)) else {
        return Vec::new();
    };
    persist::decode_index(&index, |id| {
        let png = read_secret(&dir.join(persist::image_file(id)))?;
        // Reject anything that is not a sane PNG.
        samtix_clipboard_core::image::png_dimensions(&png)
            .filter(|(w, h)| u64::from(*w) * u64::from(*h) <= MAX_IMAGE_PIXELS)
            .map(|_| png)
    })
}

/// Delete the persisted history.
pub fn wipe(dir: &Path) {
    match std::fs::remove_dir_all(dir) {
        Ok(()) => tracing::info!("clipboard: persisted history deleted"),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
        Err(e) => tracing::warn!("clipboard: cannot delete {}: {e}", dir.display()),
    }
}

enum Job {
    Index(Vec<u8>),
    Image(u64, Arc<Vec<u8>>),
    Remove(u64),
}

/// Background writer, alive while persistence is on.
#[derive(Debug)]
pub struct Writer {
    tx: Option<Sender<Job>>,
    handle: Option<JoinHandle<()>>,
}

impl std::fmt::Debug for Job {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Job")
    }
}

impl Writer {
    pub fn start(dir: PathBuf) -> std::io::Result<Self> {
        std::fs::create_dir_all(&dir)?;
        let (tx, rx) = mpsc::channel();
        let handle = std::thread::Builder::new()
            .name("samtix-clipboard-store".into())
            .spawn(move || run(&dir, &rx))?;
        Ok(Self {
            tx: Some(tx),
            handle: Some(handle),
        })
    }

    fn send(&self, job: Job) {
        if let Some(tx) = &self.tx {
            let _ = tx.send(job);
        }
    }

    /// Save the index for `entries` (images by reference).
    pub fn save_index(&self, entries: &[Entry]) {
        self.send(Job::Index(persist::encode_index(entries)));
    }

    pub fn save_image(&self, id: u64, png: Arc<Vec<u8>>) {
        self.send(Job::Image(id, png));
    }

    pub fn remove_image(&self, id: u64) {
        self.send(Job::Remove(id));
    }

    /// Finish pending writes and stop.
    pub fn finish(mut self) {
        self.close();
    }

    fn close(&mut self) {
        self.tx = None;
        if let Some(h) = self.handle.take() {
            let _ = h.join();
        }
    }
}

impl Drop for Writer {
    fn drop(&mut self) {
        self.close();
    }
}

fn run(dir: &Path, rx: &Receiver<Job>) {
    while let Ok(first) = rx.recv() {
        // Apply everything queued; only the newest index is written.
        let mut index = None;
        for job in std::iter::once(first).chain(rx.try_iter()) {
            let r = match job {
                Job::Index(b) => {
                    index = Some(b);
                    Ok(())
                }
                Job::Image(id, png) => write_secret(&dir.join(persist::image_file(id)), &png),
                Job::Remove(id) => match std::fs::remove_file(dir.join(persist::image_file(id))) {
                    Err(e) if e.kind() != std::io::ErrorKind::NotFound => Err(e),
                    _ => Ok(()),
                },
            };
            if let Err(e) = r {
                tracing::warn!("clipboard: cannot save history: {e}");
            }
        }
        if let Some(b) = index
            && let Err(e) = write_secret(&dir.join(INDEX), &b)
        {
            tracing::warn!("clipboard: cannot save history index: {e}");
        }
    }
}

#[cfg(all(test, windows))]
mod tests {
    use samtix_clipboard_core::history::{Content, History, Limits};

    use super::*;

    #[test]
    fn persisted_history_round_trip_is_encrypted() {
        let tmp = tempfile::tempdir().expect("tmp");
        let dir = dir_in(tmp.path());
        let limits = Limits {
            max_items: 10,
            max_bytes: 1 << 20,
            keep_days: 0,
        };
        let mut h = History::new();
        h.add(
            Content::text("Samtix secret سر"),
            samtix_clipboard_core::history::Origin::Local,
            1,
            limits,
        );
        let img = samtix_clipboard_core::formats::Bgra {
            width: 2,
            height: 2,
            pixels: vec![255; 16],
        };
        let png = Arc::new(samtix_clipboard_core::image::encode_png(&img).expect("png"));
        let added = h.add(
            Content::Image(samtix_clipboard_core::history::ImageContent {
                width: 2,
                height: 2,
                png: Arc::clone(&png),
                thumb: None,
            }),
            samtix_clipboard_core::history::Origin::Local,
            2,
            limits,
        );
        let w = Writer::start(dir.clone()).expect("writer");
        w.save_image(added.id, png);
        w.save_index(h.entries());
        w.finish();
        for f in std::fs::read_dir(&dir).expect("dir") {
            let raw = std::fs::read(f.expect("entry").path()).expect("read");
            assert!(
                !raw.windows(6).any(|x| x == b"Samtix"),
                "plain text on disk"
            );
        }
        let back = load(&dir);
        assert_eq!(back.len(), 2);
        assert_eq!(
            back,
            h.entries()
                .iter()
                .cloned()
                .map(|mut e| {
                    if let Content::Image(i) = &mut e.content {
                        i.thumb = None;
                    }
                    e
                })
                .collect::<Vec<_>>()
        );
        wipe(&dir);
        assert!(!dir.exists());
        assert!(load(&dir).is_empty());
    }
}
