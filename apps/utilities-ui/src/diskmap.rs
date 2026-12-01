//! Disk space map commands. The scan runs on its own thread
//! ([`crate::scan`]); the UI gets `dm-progress` events while it runs and
//! `dm-done` at the end, then asks for views of the finished tree.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use samtix_module_utilities::disk_map;
use samtix_utilities_core::diskmap::{
    ExtView, FileView, NodeId, NodeView, Progress, ROOT, TreeView,
};
use serde::Serialize;
use serde_json::Value;
use tauri::{AppHandle, Emitter, State};

use crate::common::{CmdResult, Common, Config, is_within};
use crate::scan::{self, Options, Scan};

/// Children per node sent for the chart (the rest is summed).
const MAX_CHILDREN: usize = 48;
/// Rows in each list.
const LIST_ROWS: usize = 200;

#[derive(Default)]
pub struct DiskState {
    scan: Mutex<Option<Arc<Scan>>>,
    /// Folder from the command line (Explorer menu), used once.
    pub initial: Mutex<Option<String>>,
}

impl DiskState {
    fn current(&self) -> CmdResult<Arc<Scan>> {
        self.scan
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .filter(|s| s.is_done())
            .ok_or_else(|| "no finished scan".to_owned())
    }
}

#[derive(Serialize)]
pub struct DriveRow {
    path: String,
    label: String,
    total: u64,
    free: u64,
    removable: bool,
}

#[derive(Serialize)]
pub struct DmStartup {
    #[serde(flatten)]
    common: Common,
    settings: Value,
    initial_path: Option<String>,
    drives: Vec<DriveRow>,
}

#[derive(Clone, Serialize)]
struct ProgressEvent {
    #[serde(flatten)]
    progress: Progress,
    elapsed_ms: u64,
}

#[derive(Clone, Serialize)]
struct DoneEvent {
    root: String,
    cancelled: bool,
    elapsed_ms: u64,
    #[serde(flatten)]
    progress: Progress,
}

#[derive(Serialize)]
pub struct View {
    tree: TreeView,
    path: String,
    ancestors: Vec<NodeView>,
}

#[derive(Serialize)]
pub struct DirRow {
    #[serde(flatten)]
    node: NodeView,
    path: String,
}

#[derive(Serialize)]
pub struct Lists {
    files: Vec<FileView>,
    dirs: Vec<DirRow>,
    extensions: Vec<ExtView>,
}

#[tauri::command(async)]
pub fn dm_startup(cfg: State<'_, Config>, s: State<'_, DiskState>) -> DmStartup {
    DmStartup {
        common: cfg.common(),
        settings: cfg.module(disk_map::ID, disk_map::default_settings()),
        initial_path: s
            .initial
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .take(),
        drives: dm_drives(),
    }
}

#[tauri::command(async)]
pub fn dm_drives() -> Vec<DriveRow> {
    samtix_platform::fsops::drives()
        .into_iter()
        .map(|d| DriveRow {
            path: d.path,
            label: d.label,
            total: d.total,
            free: d.free,
            removable: d.removable,
        })
        .collect()
}

/// Start scanning `path` (cancels a scan still running).
#[tauri::command(async)]
pub fn dm_scan(
    app: AppHandle,
    cfg: State<'_, Config>,
    s: State<'_, DiskState>,
    path: String,
) -> CmdResult<()> {
    let root = std::path::absolute(PathBuf::from(path.trim())).map_err(|e| e.to_string())?;
    if !root.is_dir() {
        return Err("not-a-folder".into());
    }
    let settings = cfg.module(disk_map::ID, disk_map::default_settings());
    let opts = Options {
        include_hidden: settings
            .get("show_hidden")
            .and_then(Value::as_bool)
            .unwrap_or(true),
        ..Options::default()
    };
    let scan = Scan::new(&root);
    if let Some(old) = s
        .scan
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .replace(Arc::clone(&scan))
    {
        old.cancel();
    }
    std::thread::spawn(move || {
        scan::run(&scan, opts, |progress| {
            let _ = app.emit(
                "dm-progress",
                ProgressEvent {
                    progress,
                    elapsed_ms: scan.elapsed_ms(),
                },
            );
        });
        tracing::info!(
            nodes = scan.tree().node_count(),
            ms = scan.elapsed_ms(),
            cancelled = scan.is_cancelled(),
            "disk map scan done"
        );
        let _ = app.emit(
            "dm-done",
            DoneEvent {
                root: root.display().to_string(),
                cancelled: scan.is_cancelled(),
                elapsed_ms: scan.elapsed_ms(),
                progress: scan.progress(),
            },
        );
    });
    Ok(())
}

#[tauri::command(async)]
pub fn dm_cancel(s: State<'_, DiskState>) {
    if let Some(scan) = s
        .scan
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        scan.cancel();
    }
}

/// `node` with its children (two levels for the chart).
#[tauri::command(async)]
pub fn dm_view(s: State<'_, DiskState>, node: NodeId, depth: u32) -> CmdResult<View> {
    let scan = s.current()?;
    let t = scan.tree();
    let tree = t
        .subtree(node, depth.clamp(1, 3), MAX_CHILDREN)
        .ok_or("unknown node")?;
    Ok(View {
        path: t
            .path(node)
            .map(|p| p.display().to_string())
            .unwrap_or_default(),
        ancestors: t.ancestors(node),
        tree,
    })
}

#[tauri::command(async)]
pub fn dm_lists(s: State<'_, DiskState>) -> CmdResult<Lists> {
    let scan = s.current()?;
    let t = scan.tree();
    Ok(Lists {
        files: t.largest_files(LIST_ROWS),
        dirs: t
            .largest_dirs(LIST_ROWS)
            .into_iter()
            .map(|(node, path)| DirRow { node, path })
            .collect(),
        extensions: t.extensions(LIST_ROWS),
    })
}

/// What an action applies to: a node of the tree, or a file of the
/// "largest files" list (`dir` + `name`).
#[derive(Debug, serde::Deserialize)]
pub struct Target {
    node: Option<NodeId>,
    dir: Option<NodeId>,
    name: Option<String>,
}

/// One file name: no separators, no `.`/`..`, no drive prefix.
fn is_plain_name(name: &str) -> bool {
    let mut parts = std::path::Path::new(name).components();
    matches!(
        (parts.next(), parts.next()),
        (Some(std::path::Component::Normal(_)), None)
    ) && !name.contains(['/', '\\', ':'])
}

fn resolve(scan: &Scan, target: &Target) -> CmdResult<(PathBuf, Option<NodeId>)> {
    let t = scan.tree();
    let (path, node) = match (target.node, target.dir, &target.name) {
        (Some(n), _, _) => (t.path(n), Some(n)),
        (None, Some(dir), Some(name)) if is_plain_name(name) => {
            (t.path(dir).map(|p| p.join(name)), t.find_file(dir, name))
        }
        _ => (None, None),
    };
    let path = path.ok_or("unknown item")?;
    // Only ever act inside the scanned folder.
    if !is_within(&path, t.root_path()) {
        return Err("outside the scanned folder".into());
    }
    Ok((path, node))
}

#[tauri::command(async)]
pub fn dm_reveal(s: State<'_, DiskState>, target: Target) -> CmdResult<()> {
    let scan = s.current()?;
    let (path, _) = resolve(&scan, &target)?;
    samtix_platform::fsops::reveal(&path).map_err(|e| e.to_string())
}

/// Result of moving an item to the Recycle Bin.
#[derive(Serialize)]
#[serde(rename_all = "snake_case", tag = "status")]
pub enum RecycleResult {
    Done { root: NodeView },
    Cancelled,
    Failed { error: String },
}

#[tauri::command(async)]
pub fn dm_recycle(s: State<'_, DiskState>, target: Target) -> CmdResult<RecycleResult> {
    let scan = s.current()?;
    let (path, node) = resolve(&scan, &target)?;
    if node == Some(ROOT) || path == scan.tree().root_path() {
        return Err("the scanned folder itself cannot be removed here".into());
    }
    match samtix_platform::fsops::move_to_recycle_bin(&path) {
        Ok(()) => {
            let mut t = scan.tree();
            if let Some(n) = node {
                t.remove(n);
            }
            tracing::info!("moved to the Recycle Bin: {}", path.display());
            Ok(RecycleResult::Done {
                root: t.node(ROOT).ok_or("no root")?,
            })
        }
        Err(e) if e.kind() == std::io::ErrorKind::Interrupted => Ok(RecycleResult::Cancelled),
        Err(e) => Ok(RecycleResult::Failed {
            error: e.to_string(),
        }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn scanned() -> (tempfile::TempDir, Arc<Scan>) {
        let d = tempfile::tempdir().expect("tempdir");
        std::fs::create_dir_all(d.path().join("sub")).expect("mkdir");
        std::fs::write(d.path().join("sub/a.bin"), vec![0u8; 64]).expect("write");
        let scan = Scan::new(d.path());
        scan::run(&scan, Options::default(), |_| {});
        (d, scan)
    }

    #[test]
    fn plain_names_only() {
        assert!(is_plain_name("a.bin"));
        assert!(is_plain_name("ملف ١.txt"));
        for bad in ["", ".", "..", "..\\x", "a/b", "C:x", "\\\\srv\\x"] {
            assert!(!is_plain_name(bad), "{bad:?}");
        }
    }

    #[test]
    fn targets_resolve_inside_the_scan() {
        let (d, scan) = scanned();
        let sub = scan.tree().children(ROOT)[0].id;
        let (p, n) = resolve(
            &scan,
            &Target {
                node: None,
                dir: Some(sub),
                name: Some("a.bin".into()),
            },
        )
        .expect("file");
        assert_eq!(p, d.path().join("sub").join("a.bin"));
        assert!(n.is_some());
        let escape = Target {
            node: None,
            dir: Some(sub),
            name: Some("..\\..\\x".into()),
        };
        assert!(resolve(&scan, &escape).is_err());
        let (p, _) = resolve(
            &scan,
            &Target {
                node: Some(sub),
                dir: None,
                name: None,
            },
        )
        .expect("folder");
        assert_eq!(p, d.path().join("sub"));
    }
}
