//! Disk space map: aggregation of a scanned folder tree.
//!
//! The scanner (in `apps/utilities-ui`) walks the disk on several threads
//! and reports each folder once: [`Tree::add_dir`] for its subfolders and
//! [`Tree::add_files`] for its files. [`Tree::finish`] then adds the sizes up
//! the tree. Memory stays bounded on huge drives: every folder is a node, but
//! only the largest [`Limits::files_per_dir`] files of a folder are kept as
//! their own nodes; the rest of that folder's files become one "other files"
//! node. Totals by extension and the global list of largest files still count
//! every file.

use std::cmp::Reverse;
use std::collections::{BinaryHeap, HashMap};
use std::path::PathBuf;

use serde::Serialize;

pub type NodeId = u32;

/// The root of every tree.
pub const ROOT: NodeId = 0;

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum NodeKind {
    Dir,
    File,
    /// The smaller files of one folder, folded into one node.
    Others,
}

#[derive(Debug, Clone)]
struct Node {
    name: String,
    parent: Option<NodeId>,
    kind: NodeKind,
    /// Bytes: own size for files, total after [`Tree::finish`] for folders.
    size: u64,
    /// Number of files (1 for a file, n for an "others" node, total for a folder).
    files: u64,
    /// Number of folders below (folders only).
    dirs: u64,
    children: Vec<NodeId>,
    /// The folder could not be read completely.
    error: bool,
    removed: bool,
    /// Extensions of the files folded into an "others" node, so removing it
    /// keeps the extension totals right.
    folded_ext: Vec<(String, u64, u64)>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Largest files kept as their own nodes per folder.
    pub files_per_dir: usize,
    /// Length of the global "largest files" list.
    pub top_files: usize,
}

impl Default for Limits {
    fn default() -> Self {
        Self {
            files_per_dir: 48,
            top_files: 500,
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct ExtStat {
    pub size: u64,
    pub files: u64,
}

/// One node, as the UI sees it.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct NodeView {
    pub id: NodeId,
    pub name: String,
    pub kind: NodeKind,
    pub size: u64,
    pub files: u64,
    pub dirs: u64,
    pub has_children: bool,
    pub error: bool,
}

/// A node with its children down to some depth (for the treemap).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct TreeView {
    #[serde(flatten)]
    pub node: NodeView,
    pub children: Vec<TreeView>,
    /// Size of the children that were left out (too small or too many).
    pub rest: u64,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct FileView {
    pub path: String,
    pub name: String,
    pub size: u64,
    /// Folder that contains the file.
    pub dir: NodeId,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct ExtView {
    /// Lower-case extension without the dot; empty for files without one.
    pub ext: String,
    pub size: u64,
    pub files: u64,
}

/// Totals while scanning (for the progress display).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize)]
pub struct Progress {
    pub files: u64,
    pub dirs: u64,
    pub bytes: u64,
    pub errors: u64,
}

#[derive(Debug)]
pub struct Tree {
    root_path: PathBuf,
    nodes: Vec<Node>,
    extensions: HashMap<String, ExtStat>,
    /// Min-heap of the largest files: (size, folder, name).
    top: BinaryHeap<Reverse<(u64, NodeId, String)>>,
    limits: Limits,
    progress: Progress,
    finished: bool,
}

/// Lower-case extension of a file name (`Photo.JPG` → `jpg`, `.gitignore`
/// → empty, `archive.tar.gz` → `gz`).
pub fn extension_of(name: &str) -> String {
    match name.rfind('.') {
        Some(0) | None => String::new(),
        Some(i) if i + 1 == name.len() => String::new(),
        Some(i) => name[i + 1..].to_lowercase(),
    }
}

impl Tree {
    /// A tree for the folder at `root_path` (shown as its full path).
    pub fn new(root_path: impl Into<PathBuf>, limits: Limits) -> Self {
        let root_path = root_path.into();
        let root = Node {
            name: root_path.display().to_string(),
            parent: None,
            kind: NodeKind::Dir,
            size: 0,
            files: 0,
            dirs: 0,
            children: Vec::new(),
            error: false,
            removed: false,
            folded_ext: Vec::new(),
        };
        Self {
            root_path,
            nodes: vec![root],
            extensions: HashMap::new(),
            top: BinaryHeap::new(),
            limits: Limits {
                files_per_dir: limits.files_per_dir.max(1),
                top_files: limits.top_files.max(1),
            },
            progress: Progress::default(),
            finished: false,
        }
    }

    pub fn root_path(&self) -> &std::path::Path {
        &self.root_path
    }

    pub fn progress(&self) -> Progress {
        self.progress
    }

    pub fn is_finished(&self) -> bool {
        self.finished
    }

    fn get(&self, id: NodeId) -> Option<&Node> {
        self.nodes.get(id as usize).filter(|n| !n.removed)
    }

    fn push(&mut self, node: Node) -> Option<NodeId> {
        let id = NodeId::try_from(self.nodes.len()).ok()?;
        if let Some(parent) = node.parent.and_then(|p| self.nodes.get_mut(p as usize)) {
            parent.children.push(id);
        }
        self.nodes.push(node);
        Some(id)
    }

    /// Add subfolder `name` of `parent`. `None` if `parent` is not a folder
    /// or the scan is finished.
    pub fn add_dir(&mut self, parent: NodeId, name: impl Into<String>) -> Option<NodeId> {
        if self.finished || self.get(parent)?.kind != NodeKind::Dir {
            return None;
        }
        self.progress.dirs += 1;
        self.push(Node {
            name: name.into(),
            parent: Some(parent),
            kind: NodeKind::Dir,
            size: 0,
            files: 0,
            dirs: 0,
            children: Vec::new(),
            error: false,
            removed: false,
            folded_ext: Vec::new(),
        })
    }

    /// Add the files `(name, bytes)` of folder `dir` (call once per folder).
    pub fn add_files(&mut self, dir: NodeId, mut files: Vec<(String, u64)>) {
        if self.finished || self.get(dir).map(|n| n.kind) != Some(NodeKind::Dir) {
            return;
        }
        for (name, size) in &files {
            self.progress.files += 1;
            self.progress.bytes += size;
            let e = self.extensions.entry(extension_of(name)).or_default();
            e.size += size;
            e.files += 1;
            if self.top.len() < self.limits.top_files {
                self.top.push(Reverse((*size, dir, name.clone())));
            } else if self.top.peek().is_some_and(|Reverse((s, _, _))| s < size) {
                self.top.pop();
                self.top.push(Reverse((*size, dir, name.clone())));
            }
        }
        files.sort_by(|a, b| b.1.cmp(&a.1).then_with(|| a.0.cmp(&b.0)));
        let keep = self.limits.files_per_dir.min(files.len());
        let folded = files.split_off(keep);
        for (name, size) in files {
            self.push(Node {
                name,
                parent: Some(dir),
                kind: NodeKind::File,
                size,
                files: 1,
                dirs: 0,
                children: Vec::new(),
                error: false,
                removed: false,
                folded_ext: Vec::new(),
            });
        }
        if !folded.is_empty() {
            let mut ext: HashMap<String, (u64, u64)> = HashMap::new();
            for (name, size) in &folded {
                let e = ext.entry(extension_of(name)).or_default();
                e.0 += size;
                e.1 += 1;
            }
            self.push(Node {
                name: String::new(),
                parent: Some(dir),
                kind: NodeKind::Others,
                size: folded.iter().map(|f| f.1).sum(),
                files: folded.len() as u64,
                dirs: 0,
                children: Vec::new(),
                error: false,
                removed: false,
                folded_ext: ext.into_iter().map(|(k, (s, n))| (k, s, n)).collect(),
            });
        }
    }

    /// The folder could not be read (completely), e.g. access denied.
    pub fn mark_error(&mut self, dir: NodeId) {
        if let Some(n) = self.nodes.get_mut(dir as usize) {
            n.error = true;
            self.progress.errors += 1;
        }
    }

    /// Add sizes and counts up the tree. Children always have larger ids
    /// than their parent, so one backwards pass is enough.
    pub fn finish(&mut self) {
        if self.finished {
            return;
        }
        for i in (1..self.nodes.len()).rev() {
            let (size, files, dirs, is_dir, parent) = {
                let n = &self.nodes[i];
                (n.size, n.files, n.dirs, n.kind == NodeKind::Dir, n.parent)
            };
            if let Some(p) = parent.and_then(|p| self.nodes.get_mut(p as usize)) {
                p.size += size;
                p.files += files;
                p.dirs += dirs + u64::from(is_dir);
            }
        }
        for n in &mut self.nodes {
            n.children.shrink_to_fit();
        }
        self.sort_children();
        self.finished = true;
    }

    fn sort_children(&mut self) {
        let sizes: Vec<u64> = self.nodes.iter().map(|n| n.size).collect();
        for n in &mut self.nodes {
            n.children.sort_by(|a, b| {
                sizes[*b as usize]
                    .cmp(&sizes[*a as usize])
                    .then_with(|| a.cmp(b))
            });
        }
    }

    fn view(&self, id: NodeId) -> Option<NodeView> {
        let n = self.get(id)?;
        Some(NodeView {
            id,
            name: n.name.clone(),
            kind: n.kind,
            size: n.size,
            files: n.files,
            dirs: n.dirs,
            has_children: n.children.iter().any(|c| self.get(*c).is_some()),
            error: n.error,
        })
    }

    pub fn node(&self, id: NodeId) -> Option<NodeView> {
        self.view(id)
    }

    /// Children of `id`, largest first (after [`Self::finish`]).
    pub fn children(&self, id: NodeId) -> Vec<NodeView> {
        self.get(id)
            .map(|n| n.children.iter().filter_map(|c| self.view(*c)).collect())
            .unwrap_or_default()
    }

    /// `id` and its descendants down to `depth` levels, at most
    /// `max_children` per node; smaller children are summed into `rest`.
    pub fn subtree(&self, id: NodeId, depth: u32, max_children: usize) -> Option<TreeView> {
        let node = self.view(id)?;
        let mut children = Vec::new();
        let mut rest = 0;
        if depth > 0 {
            for (i, c) in self.children(id).into_iter().enumerate() {
                if i < max_children && c.size > 0 {
                    if let Some(t) = self.subtree(c.id, depth - 1, max_children) {
                        children.push(t);
                    }
                } else {
                    rest += c.size;
                }
            }
        }
        Some(TreeView {
            node,
            children,
            rest,
        })
    }

    /// Folders from the root down to `id` (for the breadcrumb).
    pub fn ancestors(&self, id: NodeId) -> Vec<NodeView> {
        let mut out = Vec::new();
        let mut cur = Some(id);
        while let Some(c) = cur {
            let Some(n) = self.get(c) else { break };
            if let Some(v) = self.view(c) {
                out.push(v);
            }
            cur = n.parent;
        }
        out.reverse();
        out
    }

    /// Full path of a node. `None` for unknown ids and "others" nodes.
    pub fn path(&self, id: NodeId) -> Option<PathBuf> {
        let mut names = Vec::new();
        let mut cur = id;
        loop {
            let n = self.get(cur)?;
            if n.kind == NodeKind::Others {
                return None;
            }
            match n.parent {
                Some(p) => {
                    names.push(n.name.as_str());
                    cur = p;
                }
                None => break,
            }
        }
        let mut p = self.root_path.clone();
        for name in names.into_iter().rev() {
            p.push(name);
        }
        Some(p)
    }

    /// The largest files anywhere in the tree, largest first.
    pub fn largest_files(&self, n: usize) -> Vec<FileView> {
        let mut v: Vec<&(u64, NodeId, String)> = self.top.iter().map(|Reverse(t)| t).collect();
        v.sort_by(|a, b| b.0.cmp(&a.0).then_with(|| a.2.cmp(&b.2)));
        v.into_iter()
            .filter_map(|(size, dir, name)| {
                let dir_path = self.path(*dir)?;
                Some(FileView {
                    path: dir_path.join(name).display().to_string(),
                    name: name.clone(),
                    size: *size,
                    dir: *dir,
                })
            })
            .take(n)
            .collect()
    }

    /// The largest folders (any depth, not the root), largest first.
    pub fn largest_dirs(&self, n: usize) -> Vec<(NodeView, String)> {
        let mut ids: Vec<NodeId> = (1..self.nodes.len() as NodeId)
            .filter(|&i| self.get(i).is_some_and(|n| n.kind == NodeKind::Dir))
            .collect();
        ids.sort_by(|a, b| {
            self.nodes[*b as usize]
                .size
                .cmp(&self.nodes[*a as usize].size)
                .then_with(|| a.cmp(b))
        });
        ids.into_iter()
            .take(n)
            .filter_map(|i| {
                let path = self.path(i)?.display().to_string();
                Some((self.view(i)?, path))
            })
            .collect()
    }

    /// Totals by extension, largest first.
    pub fn extensions(&self, n: usize) -> Vec<ExtView> {
        let mut v: Vec<ExtView> = self
            .extensions
            .iter()
            .filter(|(_, s)| s.files > 0)
            .map(|(ext, s)| ExtView {
                ext: ext.clone(),
                size: s.size,
                files: s.files,
            })
            .collect();
        v.sort_by(|a, b| b.size.cmp(&a.size).then_with(|| a.ext.cmp(&b.ext)));
        v.truncate(n);
        v
    }

    fn is_within(&self, mut id: NodeId, ancestor: NodeId) -> bool {
        loop {
            if id == ancestor {
                return true;
            }
            match self.nodes.get(id as usize).and_then(|n| n.parent) {
                Some(p) => id = p,
                None => return false,
            }
        }
    }

    /// Forget `id` and everything below it (it was moved to the Recycle
    /// Bin) and update every total. The root cannot be removed.
    pub fn remove(&mut self, id: NodeId) -> bool {
        if id == ROOT || self.get(id).is_none() {
            return false;
        }
        let (size, files, dirs, is_dir, parent) = {
            let n = &self.nodes[id as usize];
            (n.size, n.files, n.dirs, n.kind == NodeKind::Dir, n.parent)
        };
        // Extension totals of every file below.
        let mut stack = vec![id];
        while let Some(i) = stack.pop() {
            let n = &self.nodes[i as usize];
            let mut sub: Vec<(String, u64, u64)> = match n.kind {
                NodeKind::File => vec![(extension_of(&n.name), n.size, 1)],
                NodeKind::Others => n.folded_ext.clone(),
                NodeKind::Dir => Vec::new(),
            };
            stack.extend(n.children.iter().copied());
            for (ext, s, c) in sub.drain(..) {
                if let Some(e) = self.extensions.get_mut(&ext) {
                    e.size = e.size.saturating_sub(s);
                    e.files = e.files.saturating_sub(c);
                }
            }
        }
        // Largest files inside the removed part, or the removed file itself.
        let removed_file = (!is_dir).then(|| self.nodes[id as usize].name.clone());
        let top = std::mem::take(&mut self.top).into_vec();
        self.top = top
            .into_iter()
            .filter(|Reverse((_, dir, name))| {
                let inside = is_dir && self.is_within(*dir, id);
                let same = parent == Some(*dir) && removed_file.as_deref() == Some(name);
                !(inside || same)
            })
            .collect();
        let mut cur = parent;
        while let Some(p) = cur {
            let n = &mut self.nodes[p as usize];
            n.size = n.size.saturating_sub(size);
            n.files = n.files.saturating_sub(files);
            n.dirs = n.dirs.saturating_sub(dirs + u64::from(is_dir));
            cur = n.parent;
        }
        if let Some(p) = parent {
            self.nodes[p as usize].children.retain(|c| *c != id);
        }
        self.nodes[id as usize].removed = true;
        if self.finished {
            self.sort_children();
        }
        true
    }

    /// Number of nodes held (for tests and the memory budget).
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }

    /// The node of file `name` in folder `dir` (as listed by
    /// [`Self::largest_files`]). `None` when the file was folded into the
    /// folder's "others" node.
    pub fn find_file(&self, dir: NodeId, name: &str) -> Option<NodeId> {
        self.get(dir)?.children.iter().copied().find(|&c| {
            self.get(c)
                .is_some_and(|n| n.kind == NodeKind::File && n.name == name)
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn find_file_locates_listed_files() {
        let (mut t, a, _, _) = sample();
        let biggest = t.largest_files(10);
        let x = biggest.iter().find(|f| f.name == "x.MP4").expect("listed");
        let id = t.find_file(x.dir, &x.name).expect("node");
        assert_eq!(t.node(id).map(|n| n.size), Some(700));
        assert_eq!(t.find_file(a, "nope"), None);
        assert_eq!(t.find_file(a, "deep"), None, "folders are not files");
        assert!(t.remove(id));
        assert_eq!(t.find_file(a, "x.MP4"), None);
        assert!(t.largest_files(10).iter().all(|f| f.name != "x.MP4"));
    }

    fn f(name: &str, size: u64) -> (String, u64) {
        (name.to_owned(), size)
    }

    /// root
    ///  ├ a/ (x.mp4 700, y.txt 10)
    ///  │  └ deep/ (z.mp4 200)
    ///  ├ b/ (empty)
    ///  └ r.iso 1000, readme 5
    fn sample() -> (Tree, NodeId, NodeId, NodeId) {
        let mut t = Tree::new("C:\\data", Limits::default());
        let a = t.add_dir(ROOT, "a").expect("a");
        let b = t.add_dir(ROOT, "b").expect("b");
        t.add_files(ROOT, vec![f("r.iso", 1000), f("readme", 5)]);
        t.add_files(a, vec![f("y.txt", 10), f("x.MP4", 700)]);
        let deep = t.add_dir(a, "deep").expect("deep");
        t.add_files(deep, vec![f("z.mp4", 200)]);
        t.add_files(b, vec![]);
        t.finish();
        (t, a, b, deep)
    }

    #[test]
    fn totals_add_up() {
        let (t, a, b, deep) = sample();
        let root = t.node(ROOT).expect("root");
        assert_eq!(root.size, 1915);
        assert_eq!(root.files, 5);
        assert_eq!(root.dirs, 3);
        assert_eq!(
            t.node(a).map(|n| (n.size, n.files, n.dirs)),
            Some((910, 3, 1))
        );
        assert_eq!(
            t.node(b).map(|n| (n.size, n.has_children)),
            Some((0, false))
        );
        assert_eq!(t.node(deep).map(|n| n.size), Some(200));
        let p = t.progress();
        assert_eq!((p.files, p.dirs, p.bytes), (5, 3, 1915));
        assert!(t.is_finished());
    }

    #[test]
    fn children_are_sorted_largest_first() {
        let (t, ..) = sample();
        let names: Vec<String> = t.children(ROOT).into_iter().map(|c| c.name).collect();
        assert_eq!(names, ["r.iso", "a", "readme", "b"]);
    }

    #[test]
    fn paths_and_ancestors() {
        let (t, a, _, deep) = sample();
        assert_eq!(t.path(ROOT), Some(PathBuf::from("C:\\data")));
        assert_eq!(
            t.path(deep),
            Some(PathBuf::from("C:\\data").join("a").join("deep"))
        );
        let crumbs: Vec<NodeId> = t.ancestors(deep).into_iter().map(|n| n.id).collect();
        assert_eq!(crumbs, [ROOT, a, deep]);
        assert_eq!(t.path(9999), None);
    }

    #[test]
    fn lists() {
        let (t, a, ..) = sample();
        let files: Vec<(String, u64)> = t
            .largest_files(3)
            .into_iter()
            .map(|f| (f.name, f.size))
            .collect();
        assert_eq!(files, [f("r.iso", 1000), f("x.MP4", 700), f("z.mp4", 200)]);
        assert!(t.largest_files(1)[0].path.ends_with("r.iso"));

        let dirs: Vec<NodeId> = t.largest_dirs(10).into_iter().map(|(n, _)| n.id).collect();
        assert_eq!(dirs[0], a);
        assert_eq!(dirs.len(), 3);

        let ext = t.extensions(10);
        assert_eq!(ext[0].ext, "iso");
        let mp4 = ext.iter().find(|e| e.ext == "mp4").expect("mp4");
        assert_eq!((mp4.size, mp4.files), (900, 2), "case-insensitive");
        assert!(ext.iter().any(|e| e.ext.is_empty() && e.files == 1));
    }

    #[test]
    fn many_files_are_folded_but_still_counted() {
        let mut t = Tree::new(
            "D:\\",
            Limits {
                files_per_dir: 3,
                top_files: 4,
            },
        );
        let files: Vec<(String, u64)> = (1..=10).map(|i| (format!("f{i}.log"), i * 10)).collect();
        t.add_files(ROOT, files);
        t.finish();
        let kids = t.children(ROOT);
        assert_eq!(kids.len(), 4, "3 largest files + one others node");
        assert_eq!(
            kids[0].kind,
            NodeKind::Others,
            "the 7 folded files weigh most"
        );
        assert_eq!(kids[1].name, "f10.log");
        let others = kids
            .iter()
            .find(|k| k.kind == NodeKind::Others)
            .expect("others");
        assert_eq!((others.files, others.size), (7, 280));
        assert_eq!(t.node(ROOT).map(|r| (r.size, r.files)), Some((550, 10)));
        assert_eq!(t.path(others.id), None);
        let top: Vec<u64> = t.largest_files(10).into_iter().map(|f| f.size).collect();
        assert_eq!(top, [100, 90, 80, 70], "global top list keeps its cap");
        assert_eq!(t.extensions(5)[0].files, 10);
        assert_eq!(t.node_count(), 5);
    }

    #[test]
    fn subtree_limits_and_rest() {
        let (t, ..) = sample();
        let s = t.subtree(ROOT, 1, 2).expect("subtree");
        assert_eq!(s.children.len(), 2);
        assert_eq!(s.rest, 5, "readme and the empty folder");
        assert!(s.children.iter().all(|c| c.children.is_empty()), "depth 1");
        let deep = t.subtree(ROOT, 3, 10).expect("subtree");
        let a = deep
            .children
            .iter()
            .find(|c| c.node.name == "a")
            .expect("a");
        assert_eq!(a.children.len(), 3);
        assert!(t.subtree(424242, 1, 1).is_none());
    }

    #[test]
    fn remove_updates_everything() {
        let (mut t, a, _, deep) = sample();
        assert!(t.remove(deep));
        assert_eq!(
            t.node(a).map(|n| (n.size, n.files, n.dirs)),
            Some((710, 2, 0))
        );
        assert_eq!(
            t.node(ROOT).map(|n| (n.size, n.files, n.dirs)),
            Some((1715, 4, 2))
        );
        assert!(t.node(deep).is_none());
        assert!(!t.largest_files(10).iter().any(|f| f.name == "z.mp4"));
        let mp4 = t
            .extensions(10)
            .into_iter()
            .find(|e| e.ext == "mp4")
            .expect("mp4");
        assert_eq!((mp4.size, mp4.files), (700, 1));

        // Remove a single file.
        let iso = t
            .children(ROOT)
            .into_iter()
            .find(|c| c.name == "r.iso")
            .expect("iso");
        assert!(t.remove(iso.id));
        assert_eq!(t.node(ROOT).map(|n| n.size), Some(715));
        assert!(!t.extensions(10).iter().any(|e| e.ext == "iso"));
        assert_eq!(t.children(ROOT)[0].name, "a", "re-sorted");

        assert!(!t.remove(ROOT));
        assert!(!t.remove(deep), "already gone");
    }

    #[test]
    fn remove_others_node_updates_extensions() {
        let mut t = Tree::new(
            "E:\\",
            Limits {
                files_per_dir: 1,
                top_files: 10,
            },
        );
        t.add_files(ROOT, vec![f("a.bin", 50), f("b.txt", 5), f("c.txt", 4)]);
        t.finish();
        let others = t
            .children(ROOT)
            .into_iter()
            .find(|c| c.kind == NodeKind::Others)
            .expect("others");
        assert!(t.remove(others.id));
        assert!(!t.extensions(10).iter().any(|e| e.ext == "txt"));
        assert_eq!(t.node(ROOT).map(|n| (n.size, n.files)), Some((50, 1)));
    }

    #[test]
    fn errors_and_guards() {
        let mut t = Tree::new("C:\\", Limits::default());
        let a = t.add_dir(ROOT, "locked").expect("dir");
        t.mark_error(a);
        t.add_files(ROOT, vec![f("x", 1)]);
        let file = t
            .children(ROOT)
            .into_iter()
            .find(|c| c.name == "x")
            .expect("x");
        assert!(
            t.add_dir(file.id, "nope").is_none(),
            "files have no subfolders"
        );
        t.finish();
        assert!(t.node(a).expect("a").error);
        assert_eq!(t.progress().errors, 1);
        assert!(t.add_dir(ROOT, "late").is_none(), "finished");
        t.finish(); // idempotent
        assert_eq!(t.node(ROOT).map(|n| n.size), Some(1));
    }

    #[test]
    fn extensions() {
        assert_eq!(extension_of("Photo.JPG"), "jpg");
        assert_eq!(extension_of(".gitignore"), "");
        assert_eq!(extension_of("archive.tar.gz"), "gz");
        assert_eq!(extension_of("noext"), "");
        assert_eq!(extension_of("trailing."), "");
    }

    #[test]
    fn views_serialize() {
        let (t, ..) = sample();
        let s = t.subtree(ROOT, 1, 10).expect("subtree");
        let json = serde_json::to_value(&s).expect("json");
        assert_eq!(json["kind"], "dir");
        assert_eq!(json["size"], 1915);
        assert!(json["children"].is_array());
    }
}
