//! Parallel folder scan for the Disk space map.
//!
//! A few worker threads share a stack of folders still to read. Each worker
//! lists one folder with `read_dir` (Windows fills the size and attributes
//! from the directory listing itself, so no file is opened), then adds the
//! files and subfolders to the shared [`Tree`] under one short lock. Folder
//! links (junctions, symlinks) are not followed, so nothing is counted twice
//! and loops are impossible. Cancelling stops the workers between folders;
//! the partial tree is still finished and shown.

use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex, MutexGuard, PoisonError};
use std::time::{Duration, Instant};

use samtix_utilities_core::diskmap::{Limits, NodeId, Progress, ROOT, Tree};

/// How often progress is reported while scanning.
pub const PROGRESS_EVERY: Duration = Duration::from_millis(150);

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Options {
    pub threads: usize,
    /// Count hidden and system files too.
    pub include_hidden: bool,
}

impl Default for Options {
    fn default() -> Self {
        let cpus = std::thread::available_parallelism().map_or(4, |n| n.get());
        Self {
            // Disks, not CPUs, are the limit; a few threads hide latency.
            threads: cpus.clamp(2, 8),
            include_hidden: true,
        }
    }
}

/// One scan: the tree plus its flags. Shared with the commands.
#[derive(Debug)]
pub struct Scan {
    tree: Mutex<Tree>,
    cancel: AtomicBool,
    done: AtomicBool,
    started: Instant,
    elapsed_ms: Mutex<u64>,
}

impl Scan {
    pub fn new(root: impl Into<PathBuf>) -> Arc<Self> {
        Arc::new(Self {
            tree: Mutex::new(Tree::new(root, Limits::default())),
            cancel: AtomicBool::new(false),
            done: AtomicBool::new(false),
            started: Instant::now(),
            elapsed_ms: Mutex::new(0),
        })
    }

    pub fn tree(&self) -> MutexGuard<'_, Tree> {
        self.tree.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn cancel(&self) {
        self.cancel.store(true, Ordering::Relaxed);
    }

    pub fn is_cancelled(&self) -> bool {
        self.cancel.load(Ordering::Relaxed)
    }

    pub fn is_done(&self) -> bool {
        self.done.load(Ordering::Acquire)
    }

    pub fn elapsed_ms(&self) -> u64 {
        if self.is_done() {
            *self
                .elapsed_ms
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
        } else {
            self.started.elapsed().as_millis() as u64
        }
    }

    pub fn progress(&self) -> Progress {
        self.tree().progress()
    }
}

/// Folders still to read, and how many workers are reading one right now.
#[derive(Default)]
struct Queue {
    jobs: Vec<(NodeId, PathBuf)>,
    busy: usize,
}

struct Shared {
    queue: Mutex<Queue>,
    wake: Condvar,
}

/// Scan `scan`'s root. Blocks until done or cancelled; `on_progress` is
/// called from this thread every [`PROGRESS_EVERY`].
pub fn run(scan: &Arc<Scan>, opts: Options, mut on_progress: impl FnMut(Progress)) {
    let root = scan.tree().root_path().to_owned();
    let shared = Arc::new(Shared {
        queue: Mutex::new(Queue {
            jobs: vec![(ROOT, root)],
            busy: 0,
        }),
        wake: Condvar::new(),
    });
    let workers: Vec<_> = (0..opts.threads.max(1))
        .map(|_| {
            let shared = Arc::clone(&shared);
            let scan = Arc::clone(scan);
            std::thread::spawn(move || worker(&shared, &scan, opts))
        })
        .collect();
    while !workers.iter().all(|w| w.is_finished()) {
        std::thread::sleep(PROGRESS_EVERY);
        on_progress(scan.progress());
    }
    for w in workers {
        let _ = w.join();
    }
    scan.tree().finish();
    *scan
        .elapsed_ms
        .lock()
        .unwrap_or_else(PoisonError::into_inner) = scan.started.elapsed().as_millis() as u64;
    scan.done.store(true, Ordering::Release);
    on_progress(scan.progress());
}

fn lock(shared: &Shared) -> MutexGuard<'_, Queue> {
    shared.queue.lock().unwrap_or_else(PoisonError::into_inner)
}

fn worker(shared: &Shared, scan: &Scan, opts: Options) {
    loop {
        let (dir, path) = {
            let mut q = lock(shared);
            loop {
                if scan.is_cancelled() {
                    shared.wake.notify_all();
                    return;
                }
                if let Some(job) = q.jobs.pop() {
                    q.busy += 1;
                    break job;
                }
                if q.busy == 0 {
                    // Nothing queued and nobody can add more: finished.
                    shared.wake.notify_all();
                    return;
                }
                q = shared.wake.wait(q).unwrap_or_else(PoisonError::into_inner);
            }
        };
        let subdirs = read_folder(scan, dir, &path, opts);
        let mut q = lock(shared);
        q.jobs.extend(subdirs);
        q.busy -= 1;
        drop(q);
        shared.wake.notify_all();
    }
}

/// Windows file attributes (from the directory listing).
#[cfg(windows)]
fn attributes(m: &std::fs::Metadata) -> u32 {
    std::os::windows::fs::MetadataExt::file_attributes(m)
}

#[cfg(not(windows))]
fn attributes(_m: &std::fs::Metadata) -> u32 {
    0
}

const ATTR_HIDDEN: u32 = 0x2;
const ATTR_REPARSE_POINT: u32 = 0x400;

fn is_hidden(name: &str, attrs: u32) -> bool {
    attrs & ATTR_HIDDEN != 0 || (!cfg!(windows) && name.starts_with('.'))
}

/// List one folder into the tree; returns its subfolders to scan.
fn read_folder(scan: &Scan, dir: NodeId, path: &Path, opts: Options) -> Vec<(NodeId, PathBuf)> {
    let entries = match std::fs::read_dir(path) {
        Ok(e) => e,
        Err(_) => {
            let mut t = scan.tree();
            t.mark_error(dir);
            t.add_files(dir, Vec::new());
            return Vec::new();
        }
    };
    let mut files = Vec::new();
    let mut dirs = Vec::new();
    let mut error = false;
    for entry in entries {
        let Ok(entry) = entry else {
            error = true;
            continue;
        };
        // From the listing itself; links are not followed.
        let Ok(meta) = entry.metadata() else {
            error = true;
            continue;
        };
        let name = entry.file_name().to_string_lossy().into_owned();
        let attrs = attributes(&meta);
        if !opts.include_hidden && is_hidden(&name, attrs) {
            continue;
        }
        let ft = meta.file_type();
        if ft.is_dir() {
            // Junctions and folder symlinks point at folders counted
            // elsewhere (or at themselves).
            if attrs & ATTR_REPARSE_POINT == 0 && !ft.is_symlink() {
                dirs.push(name);
            }
        } else if ft.is_file() {
            // Cloud placeholders are reparse points too: their logical size
            // is what Explorer shows, so count them.
            files.push((name, meta.len()));
        }
    }
    let mut t = scan.tree();
    if error {
        t.mark_error(dir);
    }
    let out = dirs
        .into_iter()
        .filter_map(|name| {
            let child = path.join(&name);
            t.add_dir(dir, name).map(|id| (id, child))
        })
        .collect();
    t.add_files(dir, files);
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// A small tree of our own in a temp folder.
    fn sample() -> tempfile::TempDir {
        let d = tempfile::tempdir().expect("tempdir");
        let p = d.path();
        fs::create_dir_all(p.join("a/deep")).expect("mkdir");
        fs::create_dir_all(p.join("b")).expect("mkdir");
        fs::write(p.join("root.bin"), vec![0u8; 1000]).expect("write");
        fs::write(p.join("a/x.mp4"), vec![0u8; 700]).expect("write");
        fs::write(p.join("a/y.txt"), vec![0u8; 10]).expect("write");
        fs::write(p.join("a/deep/z.mp4"), vec![0u8; 200]).expect("write");
        for i in 0..60 {
            fs::write(p.join(format!("b/f{i}.log")), vec![0u8; i + 1]).expect("write");
        }
        d
    }

    #[test]
    fn scans_a_folder_tree() {
        let d = sample();
        let scan = Scan::new(d.path());
        let mut reports = 0;
        run(
            &scan,
            Options {
                threads: 3,
                include_hidden: true,
            },
            |_| reports += 1,
        );
        assert!(scan.is_done() && reports >= 1);
        let t = scan.tree();
        let root = t.node(ROOT).expect("root");
        let logs: u64 = (1..=60).sum();
        assert_eq!(root.size, 1000 + 700 + 10 + 200 + logs);
        assert_eq!(root.files, 4 + 60);
        assert_eq!(root.dirs, 3);
        assert_eq!(t.progress().errors, 0);
        let exts: Vec<String> = t.extensions(10).into_iter().map(|e| e.ext).collect();
        assert_eq!(exts, ["log", "bin", "mp4", "txt"]);
        let biggest = t.largest_files(1);
        assert_eq!(biggest[0].name, "root.bin");
        assert_eq!(PathBuf::from(&biggest[0].path), d.path().join("root.bin"));
    }

    #[test]
    fn single_thread_gives_the_same_totals() {
        let d = sample();
        let a = Scan::new(d.path());
        run(
            &a,
            Options {
                threads: 1,
                include_hidden: true,
            },
            |_| {},
        );
        let b = Scan::new(d.path());
        run(
            &b,
            Options {
                threads: 8,
                include_hidden: true,
            },
            |_| {},
        );
        assert_eq!(a.tree().node(ROOT), b.tree().node(ROOT));
    }

    #[test]
    fn cancel_stops_early_and_still_finishes() {
        let d = sample();
        let scan = Scan::new(d.path());
        scan.cancel();
        run(&scan, Options::default(), |_| {});
        assert!(scan.is_done() && scan.is_cancelled());
        // Nothing was read, but the tree is usable.
        assert!(scan.tree().node(ROOT).is_some());
    }

    #[test]
    fn unreadable_root_is_marked() {
        let d = tempfile::tempdir().expect("tempdir");
        let scan = Scan::new(d.path().join("missing"));
        run(&scan, Options::default(), |_| {});
        let t = scan.tree();
        assert_eq!(t.progress().errors, 1);
        assert!(t.node(ROOT).expect("root").error);
    }

    #[cfg(windows)]
    #[test]
    fn hidden_files_can_be_left_out() {
        let d = tempfile::tempdir().expect("tempdir");
        let f = d.path().join("secret.bin");
        fs::write(&f, vec![0u8; 50]).expect("write");
        fs::write(d.path().join("plain.bin"), vec![0u8; 5]).expect("write");
        let status = std::process::Command::new("attrib")
            .arg("+h")
            .arg(&f)
            .status()
            .expect("attrib");
        assert!(status.success());
        let scan = Scan::new(d.path());
        run(
            &scan,
            Options {
                threads: 1,
                include_hidden: false,
            },
            |_| {},
        );
        assert_eq!(scan.tree().node(ROOT).map(|n| n.size), Some(5));
        let scan = Scan::new(d.path());
        run(
            &scan,
            Options {
                threads: 1,
                include_hidden: true,
            },
            |_| {},
        );
        assert_eq!(scan.tree().node(ROOT).map(|n| n.size), Some(55));
    }
}
