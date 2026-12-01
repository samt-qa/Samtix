//! Executing a plan: order, swaps, and the undo journal.
//!
//! PowerRename (`lib/PowerRenameManager.cpp`, `_PerformFileOperation`) queues
//! items deepest first so a folder is renamed after everything inside it, and
//! leaves the rest to `IFileOperation`. Here the file system is behind the
//! [`RenameFs`] trait so the logic stays pure and testable. Names that are
//! swapped or chained (`a→b`, `b→c`) go through a temporary name first.

use std::collections::HashSet;
use std::io;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::plan::{Item, Preview, Status};

/// One rename inside one folder.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct RenameOp {
    pub parent: PathBuf,
    pub from: String,
    pub to: String,
}

impl RenameOp {
    pub fn new(parent: impl Into<PathBuf>, from: impl Into<String>, to: impl Into<String>) -> Self {
        Self {
            parent: parent.into(),
            from: from.into(),
            to: to.into(),
        }
    }

    pub fn reversed(&self) -> Self {
        Self {
            parent: self.parent.clone(),
            from: self.to.clone(),
            to: self.from.clone(),
        }
    }
}

/// What the executor needs from the file system.
pub trait RenameFs {
    /// Rename `from` to `to`. Must fail with `ErrorKind::AlreadyExists`
    /// rather than replace an existing `to` (a case-only change of the same
    /// entry must succeed).
    fn rename(&mut self, from: &Path, to: &Path) -> io::Result<()>;
    fn exists(&self, path: &Path) -> bool;
}

fn depth(p: &Path) -> usize {
    p.components().count()
}

/// The ops for every `Rename` preview, deepest folder first, items of the
/// same folder kept together (stable otherwise).
pub fn ops_from_preview(items: &[Item], previews: &[Preview]) -> Vec<RenameOp> {
    let ops = items
        .iter()
        .zip(previews)
        .filter(|(_, p)| p.status == Status::Rename)
        .filter_map(|(item, p)| {
            p.new_name
                .as_ref()
                .map(|n| RenameOp::new(item.parent.clone(), item.name.clone(), n.clone()))
        })
        .collect();
    order(ops)
}

/// Sort deepest first; ties grouped by parent, original order kept inside.
pub fn order(mut ops: Vec<RenameOp>) -> Vec<RenameOp> {
    let mut keyed: Vec<(usize, usize, RenameOp)> = ops
        .drain(..)
        .enumerate()
        .map(|(i, op)| (depth(&op.parent), i, op))
        .collect();
    // Deepest first, then by parent so a folder's ops are contiguous, then
    // input order.
    keyed.sort_by(|a, b| {
        b.0.cmp(&a.0)
            .then_with(|| a.2.parent.cmp(&b.2.parent))
            .then_with(|| a.1.cmp(&b.1))
    });
    keyed.into_iter().map(|(_, _, op)| op).collect()
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Failure {
    pub op: RenameOp,
    pub error: String,
}

#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Outcome {
    /// Renames that happened, in the order they took effect, as they are now
    /// on disk (`to` may be a temporary name if finishing a swap failed).
    pub done: Vec<RenameOp>,
    pub failed: Vec<Failure>,
}

fn same_name(a: &str, b: &str, case_insensitive: bool) -> bool {
    if case_insensitive {
        a.to_lowercase() == b.to_lowercase()
    } else {
        a == b
    }
}

/// A name that is free in `parent` and not used by this run.
fn temp_name(
    fs: &dyn RenameFs,
    parent: &Path,
    from: &str,
    used: &mut HashSet<String>,
    seq: &mut u32,
) -> String {
    loop {
        *seq += 1;
        let candidate = format!("~samtix-{seq}-{from}");
        if !used.contains(&candidate) && !fs.exists(&parent.join(&candidate)) {
            used.insert(candidate.clone());
            return candidate;
        }
    }
}

/// Run `ops` in the given order (use [`order`] first). Within a run of ops
/// that share a folder, targets that are still taken (by an item renamed
/// later in the same folder) go through a temporary name and are finished
/// once the folder's other ops are done.
pub fn execute(fs: &mut dyn RenameFs, ops: &[RenameOp], case_insensitive: bool) -> Outcome {
    let mut out = Outcome::default();
    let mut seq = 0u32;
    let mut start = 0;
    while start < ops.len() {
        let parent = &ops[start].parent;
        let end = ops[start..]
            .iter()
            .position(|op| &op.parent != parent)
            .map_or(ops.len(), |n| start + n);
        let group = &ops[start..end];
        start = end;

        let mut used = HashSet::new();
        let mut deferred: Vec<(&RenameOp, String)> = Vec::new();
        for op in group {
            let src = op.parent.join(&op.from);
            let dst = op.parent.join(&op.to);
            // Try directly (one system call in the common case); a target
            // that is still taken means a chain or swap: park under a
            // temporary name and finish after the folder's other ops.
            let err = match fs.rename(&src, &dst) {
                Ok(()) => {
                    out.done.push(op.clone());
                    continue;
                }
                Err(e) => e,
            };
            let taken = err.kind() == io::ErrorKind::AlreadyExists
                && !same_name(&op.from, &op.to, case_insensitive);
            if !taken {
                out.failed.push(Failure {
                    op: op.clone(),
                    error: err.to_string(),
                });
                continue;
            }
            let tmp = temp_name(fs, &op.parent, &op.from, &mut used, &mut seq);
            match fs.rename(&src, &op.parent.join(&tmp)) {
                Ok(()) => deferred.push((op, tmp)),
                Err(e) => out.failed.push(Failure {
                    op: op.clone(),
                    error: e.to_string(),
                }),
            }
        }
        for (op, tmp) in deferred {
            let tmp_path = op.parent.join(&tmp);
            match fs.rename(&tmp_path, &op.parent.join(&op.to)) {
                Ok(()) => out.done.push(op.clone()),
                Err(e) => {
                    // Put the original name back; if even that fails, record
                    // where the item is so undo can still find it.
                    if fs.rename(&tmp_path, &op.parent.join(&op.from)).is_err() {
                        out.done
                            .push(RenameOp::new(op.parent.clone(), op.from.clone(), tmp));
                    }
                    out.failed.push(Failure {
                        op: op.clone(),
                        error: e.to_string(),
                    });
                }
            }
        }
    }
    out
}

pub const JOURNAL_VERSION: u32 = 1;

/// The last operation, saved as JSON so it can be undone later, even after
/// the window was closed.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Journal {
    pub version: u32,
    /// Renames in the order they happened.
    pub entries: Vec<RenameOp>,
}

impl Journal {
    pub fn new(entries: Vec<RenameOp>) -> Self {
        Self {
            version: JOURNAL_VERSION,
            entries,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// The ops that restore the old names: reverse order, each reversed, so
    /// a renamed folder gets its old name back before its content is touched.
    pub fn undo_ops(&self) -> Vec<RenameOp> {
        self.entries.iter().rev().map(RenameOp::reversed).collect()
    }

    /// What is left to undo after an undo run that partly failed.
    pub fn remaining_after_undo(&self, undo: &Outcome) -> Journal {
        let failed: Vec<RenameOp> = undo.failed.iter().map(|f| f.op.reversed()).collect();
        let entries = self
            .entries
            .iter()
            .filter(|e| failed.contains(e))
            .cloned()
            .collect();
        Journal::new(entries)
    }
}
