//! Bulk rename engine (pure, OS-independent).
//!
//! Behaviour ported from Microsoft PowerToys PowerRename
//! (`src/modules/powerrename/lib/`, MIT):
//! - `PowerRenameRegEx.cpp` — literal/regex replace, `$1` captures, first or
//!   all matches, case sensitivity, counter advances only on a match
//! - `Enumerating.cpp` / `Enumerating.h` — `${start=,increment=,padding=}`
//! - `Helpers.cpp` — date variables (`GetDatedFileName`), trimming
//!   (`GetTrimmedFileName`), case transforms (`GetTransformedFileName`)
//! - `Renaming.cpp` — name-only/extension-only, exclusions, invalid
//!   characters and path-length checks (`DoRename`)
//! - `PowerRenameManager.cpp` — deepest-first execution order
//!
//! Additions: Arabic normalization ([`arabic`]), reserved-name and duplicate
//! detection, swap-safe execution and a JSON undo journal ([`exec`]).
//!
//! The crate never touches the OS: file times come in as [`LocalDateTime`]
//! data, existence checks and renames go through closures and the
//! [`RenameFs`] trait.
#![forbid(unsafe_code)]

pub mod arabic;
pub mod case;
pub mod datetime;
pub mod exec;
pub mod folders;
pub mod options;
pub mod plan;
pub mod template;
pub mod validate;

pub use datetime::LocalDateTime;
pub use exec::{Failure, Journal, Outcome, RenameFs, RenameOp, execute, ops_from_preview, order};
pub use options::{
    ApplyTo, ArabicOptions, DateNames, Digits, Limits, Options, TextCase, TimeSource,
};
pub use plan::{Item, PlanError, Preview, Renamer, Status, preview, split_ext};
pub use template::Counter;
pub use validate::Conflict;

#[cfg(test)]
mod tests;
