//! Computing new names (the live preview) and detecting conflicts.
//!
//! Ported from PowerRename `lib/Renaming.cpp` (`DoRename`: exclusions,
//! name-only/extension-only split, trim, case transform, unchanged check,
//! invalid characters, path length) and `lib/PowerRenameRegEx.cpp`
//! (`Replace`: literal or regex search, first or all matches, case
//! sensitivity, the counter only advances for items that matched).

use std::collections::HashMap;
use std::path::{Path, PathBuf};

use regex::{Regex, RegexBuilder};
use serde::{Deserialize, Serialize};

use crate::arabic;
use crate::case;
use crate::datetime::LocalDateTime;
use crate::options::{ApplyTo, Limits, Options, TextCase, TimeSource};
use crate::template::Template;
use crate::validate::{Conflict, check_name, utf16_len};

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum PlanError {
    #[error("invalid regular expression: {0}")]
    InvalidRegex(String),
}

/// One file or folder to (possibly) rename.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Item {
    /// Folder that contains the item.
    pub parent: PathBuf,
    /// Current name (last path component).
    pub name: String,
    pub is_dir: bool,
    /// 0 for selected items, 1+ for items found inside a selected folder.
    pub depth: u32,
    /// The checkbox in the preview.
    pub selected: bool,
    pub created: Option<LocalDateTime>,
    pub modified: Option<LocalDateTime>,
}

impl Item {
    pub fn new(parent: impl Into<PathBuf>, name: impl Into<String>, is_dir: bool) -> Self {
        Self {
            parent: parent.into(),
            name: name.into(),
            is_dir,
            depth: 0,
            selected: true,
            created: None,
            modified: None,
        }
    }

    pub fn path(&self) -> PathBuf {
        self.parent.join(&self.name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Status {
    /// Nothing to do: no match, or the new name equals the old one.
    Unchanged,
    /// Filtered out by the files/folders/subfolders options.
    Excluded,
    /// Unticked in the preview (the would-be name is still shown).
    Unchecked,
    /// Will be renamed.
    Rename,
    /// Would be renamed, but the new name cannot be used.
    Conflict,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Preview {
    /// The new name, when it differs from the current one.
    pub new_name: Option<String>,
    pub status: Status,
    pub conflict: Option<Conflict>,
}

/// Split `name` into stem and extension (`photo.tar.gz` → `photo.tar`, `gz`).
/// A leading dot does not start an extension (`.gitignore` has none).
pub fn split_ext(name: &str) -> (&str, Option<&str>) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], Some(&name[i + 1..])),
        _ => (name, None),
    }
}

fn join_ext(stem: &str, ext: Option<&str>) -> String {
    match ext {
        Some(e) => format!("{stem}.{e}"),
        None => stem.to_owned(),
    }
}

/// Remove leading whitespace and trailing whitespace and dots
/// (PowerRename `GetTrimmedFileName`; Windows drops trailing dots anyway).
fn trim_name(s: &str) -> &str {
    s.trim_start()
        .trim_end_matches(|c: char| c.is_whitespace() || c == '.')
}

/// Apply `f` to the part of `name` selected by `scope`.
fn map_scope(name: &str, is_dir: bool, scope: ApplyTo, f: impl Fn(&str) -> String) -> String {
    if is_dir {
        return f(name);
    }
    let (stem, ext) = split_ext(name);
    match scope {
        ApplyTo::Both => f(name),
        ApplyTo::NameOnly => join_ext(&f(stem), ext),
        ApplyTo::ExtensionOnly => match ext {
            Some(e) => join_ext(stem, Some(&f(e))),
            None => name.to_owned(),
        },
    }
}

/// Word-based case modes act on the stem only (the extension keeps its case).
fn apply_case(name: &str, is_dir: bool, scope: ApplyTo, mode: TextCase) -> String {
    match mode {
        TextCase::None => name.to_owned(),
        TextCase::Upper | TextCase::Lower => {
            map_scope(name, is_dir, scope, |s| case::transform(s, mode))
        }
        TextCase::Title | TextCase::Capitalize | TextCase::Sentence => {
            if scope == ApplyTo::ExtensionOnly && !is_dir {
                return name.to_owned();
            }
            if is_dir {
                return case::transform(name, mode);
            }
            let (stem, ext) = split_ext(name);
            join_ext(&case::transform(stem, mode), ext)
        }
    }
}

/// Compiled options, reusable for many items.
#[derive(Debug)]
pub struct Renamer {
    opts: Options,
    regex: Option<Regex>,
    template: Template,
}

impl Renamer {
    pub fn new(opts: &Options) -> Result<Self, PlanError> {
        let regex = if opts.search.is_empty() {
            None
        } else {
            let pattern = if opts.use_regex {
                opts.search.clone()
            } else {
                regex::escape(&opts.search)
            };
            let re = RegexBuilder::new(&pattern)
                .case_insensitive(!opts.case_sensitive)
                .size_limit(1 << 22)
                .build()
                .map_err(|e| PlanError::InvalidRegex(e.to_string()))?;
            Some(re)
        };
        Ok(Self {
            template: Template::parse(&opts.replace, opts.use_regex),
            regex,
            opts: opts.clone(),
        })
    }

    pub fn options(&self) -> &Options {
        &self.opts
    }

    /// Whether the item takes part at all (files/folders/subfolders and
    /// subfolder-levels filters).
    pub fn includes(&self, item: &Item) -> bool {
        let o = &self.opts;
        !((item.is_dir && !o.include_folders)
            || (!item.is_dir && !o.include_files)
            || !o.includes_depth(item.depth)
            || (item.is_dir && o.apply_to == ApplyTo::ExtensionOnly))
    }

    /// The new name of `item` for counter position `index`, and whether the
    /// search matched (which advances the counter). `None` = unchanged.
    pub fn rename_one(&self, item: &Item, index: u64) -> (Option<String>, bool) {
        let o = &self.opts;
        let mut matched = false;
        let mut name = item.name.clone();

        if let Some(re) = &self.regex {
            let (stem, ext) = split_ext(&item.name);
            let source = match (item.is_dir, o.apply_to) {
                (true, _) | (false, ApplyTo::Both) => item.name.as_str(),
                (false, ApplyTo::NameOnly) => stem,
                (false, ApplyTo::ExtensionOnly) => ext.unwrap_or(""),
            };
            let skip = !item.is_dir && o.apply_to == ApplyTo::ExtensionOnly && ext.is_none();
            if !skip && re.is_match(source) {
                matched = true;
                let time = match o.time_source {
                    TimeSource::Created => item.created.as_ref(),
                    TimeSource::Modified => item.modified.as_ref(),
                };
                let replaced = if o.use_regex {
                    let rep = self.template.render(index, time, o.date_names, true);
                    if o.match_all {
                        re.replace_all(source, rep.as_str()).into_owned()
                    } else {
                        re.replace(source, rep.as_str()).into_owned()
                    }
                } else {
                    let rep = self.template.render(index, time, o.date_names, false);
                    let rep = regex::NoExpand(&rep);
                    if o.match_all {
                        re.replace_all(source, rep).into_owned()
                    } else {
                        re.replace(source, rep).into_owned()
                    }
                };
                name = match (item.is_dir, o.apply_to) {
                    (true, _) | (false, ApplyTo::Both) => replaced,
                    (false, ApplyTo::NameOnly) => join_ext(&replaced, ext),
                    (false, ApplyTo::ExtensionOnly) => join_ext(stem, Some(&replaced)),
                };
            }
        }

        let transforms = o.arabic.is_active() || o.text_case != TextCase::None;
        if !matched && !transforms {
            return (None, false);
        }
        let mut new = trim_name(&name).to_owned();
        if o.arabic.is_active() {
            new = map_scope(&new, item.is_dir, o.apply_to, |s| {
                arabic::normalize(s, &o.arabic)
            });
        }
        new = apply_case(&new, item.is_dir, o.apply_to, o.text_case);
        if new == item.name {
            (None, matched)
        } else {
            (Some(new), matched)
        }
    }
}

fn fold(s: &str, case_insensitive: bool) -> String {
    if case_insensitive {
        s.to_lowercase()
    } else {
        s.to_owned()
    }
}

/// Compute the preview for every item and mark conflicts.
///
/// `exists(path)` tells whether a path is taken on disk by something that is
/// not in `items`; it is only asked for names no item currently holds.
pub fn preview(
    items: &[Item],
    opts: &Options,
    limits: &Limits,
    exists: impl FnMut(&Path) -> bool,
) -> Result<Vec<Preview>, PlanError> {
    let renamer = Renamer::new(opts)?;
    let mut out = Vec::with_capacity(items.len());
    let mut index = 0u64;
    for item in items {
        if !renamer.includes(item) {
            out.push(Preview {
                new_name: None,
                status: Status::Excluded,
                conflict: None,
            });
            continue;
        }
        let (new_name, matched) = renamer.rename_one(item, index);
        if matched && item.selected {
            index += 1;
        }
        let status = match (&new_name, item.selected) {
            (None, _) => Status::Unchanged,
            (Some(_), false) => Status::Unchecked,
            (Some(_), true) => Status::Rename,
        };
        out.push(Preview {
            new_name,
            status,
            conflict: None,
        });
    }
    mark_conflicts(items, &mut out, limits, exists);
    Ok(out)
}

/// Single-name rules, duplicates and collisions with names that stay.
pub fn mark_conflicts(
    items: &[Item],
    previews: &mut [Preview],
    limits: &Limits,
    mut exists: impl FnMut(&Path) -> bool,
) {
    let ci = limits.case_insensitive;

    // Per-name checks.
    let mut parent_len: HashMap<&Path, usize> = HashMap::new();
    for (item, p) in items.iter().zip(previews.iter_mut()) {
        if p.status != Status::Rename {
            continue;
        }
        let Some(new) = &p.new_name else { continue };
        let plen = *parent_len
            .entry(item.parent.as_path())
            .or_insert_with(|| utf16_len(&item.parent.to_string_lossy()));
        if let Some(c) = check_name(new, item.is_dir, plen, limits) {
            p.status = Status::Conflict;
            p.conflict = Some(c);
        }
    }

    // Current names: (parent, folded name) → item index.
    let mut current: HashMap<(&Path, String), usize> = HashMap::with_capacity(items.len());
    for (i, item) in items.iter().enumerate() {
        current.insert((item.parent.as_path(), fold(&item.name, ci)), i);
    }

    // Duplicates among new names.
    let mut targets: HashMap<(&Path, String), Vec<usize>> = HashMap::new();
    for (i, (item, p)) in items.iter().zip(previews.iter()).enumerate() {
        if p.status == Status::Rename
            && let Some(new) = &p.new_name
        {
            targets
                .entry((item.parent.as_path(), fold(new, ci)))
                .or_default()
                .push(i);
        }
    }
    for idx in targets.values().filter(|v| v.len() > 1) {
        for &i in idx {
            previews[i].status = Status::Conflict;
            previews[i].conflict = Some(Conflict::Duplicate);
        }
    }

    // Targets held by another item: (renaming item, holder) pairs. A case-only
    // change of the item itself is not a collision. Targets no item holds are
    // checked on disk once.
    let mut held: Vec<(usize, usize)> = Vec::new();
    for i in 0..items.len() {
        if previews[i].status != Status::Rename {
            continue;
        }
        let Some(new) = previews[i].new_name.as_deref() else {
            continue;
        };
        let item = &items[i];
        let key = fold(new, ci);
        if key == fold(&item.name, ci) {
            continue;
        }
        match current.get(&(item.parent.as_path(), key)) {
            Some(&j) => held.push((i, j)),
            None => {
                if exists(&item.parent.join(new)) {
                    previews[i].status = Status::Conflict;
                    previews[i].conflict = Some(Conflict::Exists);
                }
            }
        }
    }

    // A holder that keeps its name blocks the target. Repeat, because a
    // blocked item keeps its own name and may block another one in turn.
    loop {
        let mut changed = false;
        for &(i, j) in &held {
            if previews[i].status == Status::Rename && previews[j].status != Status::Rename {
                previews[i].status = Status::Conflict;
                previews[i].conflict = Some(Conflict::Exists);
                changed = true;
            }
        }
        if !changed {
            break;
        }
    }
}
