//! Rename options. Mirrors the PowerRename flags (`PowerRenameInterfaces.h`,
//! `PowerRenameFlags`) as plain data, plus the Arabic options that PowerRename
//! does not have.

use serde::{Deserialize, Serialize};

/// Which part of a file name the search, Arabic and case options act on.
/// Folders always use their whole name (and are skipped by `ExtensionOnly`).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ApplyTo {
    NameOnly,
    ExtensionOnly,
    #[default]
    Both,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TextCase {
    #[default]
    None,
    /// `UPPERCASE`
    Upper,
    /// `lowercase`
    Lower,
    /// Title Case, small words (`a`, `of`, `the`...) stay lowercase.
    Title,
    /// Every Word Capitalized.
    Capitalize,
    /// First letter capitalized, the rest lowercase.
    Sentence,
}

/// File time used by the `$YYYY`, `$MM`... variables.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum TimeSource {
    Created,
    #[default]
    Modified,
}

/// Language for `$MMMM`, `$MMM`, `$DDDD` and `$DDD`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum DateNames {
    #[default]
    En,
    Ar,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Digits {
    #[default]
    Keep,
    /// ٠١٢ → 012
    Western,
    /// 012 → ٠١٢
    ArabicIndic,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default, Serialize, Deserialize)]
#[serde(default)]
pub struct ArabicOptions {
    /// Remove harakat (fatha, damma, kasra, sukun, shadda, tanween...).
    pub strip_tashkeel: bool,
    /// Remove the tatweel/kashida stretch character `ـ`.
    pub strip_tatweel: bool,
    /// `أ إ آ ٱ` → `ا`
    pub normalize_hamza: bool,
    /// `ة` → `ه`
    pub taa_marbuta: bool,
    /// `ى` → `ي`
    pub alef_maqsura: bool,
    pub digits: Digits,
}

impl ArabicOptions {
    pub fn is_active(&self) -> bool {
        self.strip_tashkeel
            || self.strip_tatweel
            || self.normalize_hamza
            || self.taa_marbuta
            || self.alef_maqsura
            || self.digits != Digits::Keep
    }
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub struct Options {
    /// Text (or regular expression) to look for. Empty = no search, only the
    /// Arabic and case options apply.
    pub search: String,
    /// Replacement template: `$1` captures (regex), `${start=1,increment=1,padding=3}`
    /// counters, `$YYYY $MM $DD $hh $mm $ss`... date variables, `$$` for `$`.
    pub replace: String,
    pub use_regex: bool,
    pub case_sensitive: bool,
    /// Replace every match instead of the first one only.
    pub match_all: bool,
    pub apply_to: ApplyTo,
    pub include_files: bool,
    pub include_folders: bool,
    /// Include items found inside selected folders (recursively).
    pub include_subfolders: bool,
    /// How many folder levels below a selected folder take part when
    /// `include_subfolders` is on: `0` = all levels, `1` = only the direct
    /// content of a selected folder, `2` = also the content of its
    /// subfolders, and so on (compared with [`crate::Item::depth`]).
    pub subfolder_levels: u32,
    pub text_case: TextCase,
    pub time_source: TimeSource,
    pub date_names: DateNames,
    pub arabic: ArabicOptions,
}

impl Options {
    /// Whether an item `depth` levels below a selected folder takes part
    /// (selected items themselves, depth 0, always do).
    pub fn includes_depth(&self, depth: u32) -> bool {
        depth == 0
            || (self.include_subfolders
                && (self.subfolder_levels == 0 || depth <= self.subfolder_levels))
    }
}

impl Default for Options {
    fn default() -> Self {
        Self {
            search: String::new(),
            replace: String::new(),
            use_regex: false,
            case_sensitive: false,
            match_all: false,
            apply_to: ApplyTo::Both,
            include_files: true,
            include_folders: true,
            include_subfolders: true,
            subfolder_levels: 0,
            text_case: TextCase::None,
            time_source: TimeSource::Modified,
            date_names: DateNames::En,
            arabic: ArabicOptions::default(),
        }
    }
}

/// File-system rules used by conflict detection. The defaults are Windows'.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Limits {
    /// Longest full path for a file, in UTF-16 units (`MAX_PATH` - 1).
    pub max_file_path: usize,
    /// Longest full path for a folder (`MAX_PATH` - 12 - 1).
    pub max_dir_path: usize,
    /// Names that differ only in case are the same name.
    pub case_insensitive: bool,
    /// Check Windows-forbidden characters and reserved names (`CON`, `NUL`...).
    pub windows_names: bool,
}

impl Limits {
    pub const WINDOWS: Limits = Limits {
        max_file_path: 259,
        max_dir_path: 247,
        case_insensitive: true,
        windows_names: true,
    };

    /// Rules for the OS this binary was built for.
    pub const fn native() -> Limits {
        if cfg!(windows) {
            Self::WINDOWS
        } else {
            Limits {
                max_file_path: 4095,
                max_dir_path: 4095,
                case_insensitive: cfg!(target_os = "macos"),
                windows_names: false,
            }
        }
    }
}

impl Default for Limits {
    fn default() -> Self {
        Self::native()
    }
}
