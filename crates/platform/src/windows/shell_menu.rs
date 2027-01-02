//! Explorer context-menu verbs, per user (`HKCU`, no admin).
//!
//! Every verb is written to a Samtix-owned list,
//! `HKCU\Software\Samt\Samtix\ShellMenu\<Files|Folders|Background|Drives>\<key>`,
//! which the Windows 11 menu handler (`samtix_shell.dll`, see
//! [`super::shell_ext`]) reads. The classic verb under
//! `HKCU\Software\Classes\<class>\shell\<key>` is written as well, unless the
//! Windows 11 handler is on ([`set_modern`]): then the handler's "Samtix"
//! submenu replaces the classic entries, so "Show more options" does not list
//! them twice.
//!
//! `MultiSelectModel=Player` lifts the 15-item limit of the default
//! `Document` model so the classic verb stays visible for large selections.
//! Explorer may still start one process per selected item; the rename window
//! merges those launches into one window (single-instance forwarding).

use ::windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, ERROR_NO_MORE_ITEMS, WIN32_ERROR};
use ::windows::Win32::System::Registry::{
    HKEY, HKEY_CURRENT_USER, KEY_READ, REG_SZ, RRF_RT_REG_SZ, RegCloseKey, RegDeleteKeyValueW,
    RegDeleteTreeW, RegEnumKeyExW, RegGetValueW, RegOpenKeyExW, RegSetKeyValueW,
};
use ::windows::core::{HSTRING, PCWSTR, PWSTR};

use crate::shell_menu::{ShellTarget, ShellVerb};
use crate::{PlatformError, Result};

/// The Samtix-owned list of verbs (read by the Windows 11 handler).
pub(crate) const LIST_ROOT: &str = "Software\\Samt\\Samtix\\ShellMenu";

/// Value under [`LIST_ROOT`]: "1" while the Windows 11 handler is on.
const MODERN_VALUE: &str = "Modern";

pub(crate) const ALL_TARGETS: [ShellTarget; 4] = [
    ShellTarget::Files,
    ShellTarget::Folders,
    ShellTarget::FolderBackground,
    ShellTarget::Drives,
];

/// Registry class of a target and the placeholder Explorer replaces with
/// the clicked item (`%V` is the open folder for background clicks).
fn class_of(t: ShellTarget) -> (&'static str, &'static str) {
    match t {
        ShellTarget::Files => ("*", "%1"),
        ShellTarget::Folders => ("Directory", "%1"),
        ShellTarget::FolderBackground => ("Directory\\Background", "%V"),
        ShellTarget::Drives => ("Drive", "%1"),
    }
}

/// Folder of a target in the Samtix list.
pub(crate) fn list_name(t: ShellTarget) -> &'static str {
    match t {
        ShellTarget::Files => "Files",
        ShellTarget::Folders => "Folders",
        ShellTarget::FolderBackground => "Background",
        ShellTarget::Drives => "Drives",
    }
}

fn check(e: WIN32_ERROR) -> Result<()> {
    if e.is_ok() {
        Ok(())
    } else {
        Err(PlatformError::Os(e.to_hresult().message()))
    }
}

fn valid_key(key: &str) -> Result<()> {
    if !key.is_empty() && key.chars().all(|c| c.is_ascii_alphanumeric()) {
        Ok(())
    } else {
        Err(PlatformError::Os(format!("invalid verb key {key:?}")))
    }
}

fn verb_path(class: &str, key: &str) -> String {
    format!("Software\\Classes\\{class}\\shell\\{key}")
}

fn list_path(t: ShellTarget, key: &str) -> String {
    format!("{LIST_ROOT}\\{}\\{key}", list_name(t))
}

/// Quote one command-line argument for `CommandLineToArgvW` rules.
pub(crate) fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    format!("\"{}\"", arg.replace('"', "\\\""))
}

/// The extra arguments as one command-line fragment.
fn args_line(verb: &ShellVerb) -> String {
    verb.args
        .iter()
        .map(|a| quote(a))
        .collect::<Vec<_>>()
        .join(" ")
}

/// The `command` default value: `"exe" args "%1"`.
pub(crate) fn command_line(verb: &ShellVerb, placeholder: &str) -> String {
    let mut parts = vec![format!("\"{}\"", verb.exe.display())];
    parts.extend(verb.args.iter().map(|a| quote(a)));
    parts.push(format!("\"{placeholder}\""));
    parts.join(" ")
}

/// `subkey` and `name` (`None` = the key's default value) as REG_SZ.
fn set_string(subkey: &str, name: Option<&str>, value: &str) -> Result<()> {
    let subkey = HSTRING::from(subkey);
    let name = name.map(HSTRING::from);
    let name_ptr = name.as_ref().map_or(PCWSTR::null(), |n| PCWSTR(n.as_ptr()));
    let data = super::wide(value);
    // SAFETY: `subkey` and `name` are NUL-terminated wide strings alive for
    // the call (`name_ptr` is null for the default value); `data` is a
    // NUL-terminated UTF-16 buffer and the byte count matches its length.
    // RegSetKeyValueW creates the subkey when it does not exist.
    let e = unsafe {
        RegSetKeyValueW(
            HKEY_CURRENT_USER,
            &subkey,
            name_ptr,
            REG_SZ.0,
            Some(data.as_ptr().cast()),
            (data.len() * 2) as u32,
        )
    };
    check(e)
}

/// Write a REG_SZ value under `HKCU\<subkey>`.
pub(crate) fn set_value(subkey: &str, name: &str, value: &str) -> Result<()> {
    set_string(subkey, Some(name), value)
}

/// A REG_SZ value of `HKCU\<subkey>`; `None` when it is missing.
pub(crate) fn get_string(subkey: &str, name: &str) -> Option<String> {
    let subkey = HSTRING::from(subkey);
    let name = HSTRING::from(name);
    let mut bytes = 0u32;
    // SAFETY: size query (no data buffer); strings live for the call.
    let e = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &name,
            RRF_RT_REG_SZ,
            None,
            None,
            Some(&mut bytes),
        )
    };
    if e.is_err() || bytes == 0 {
        return None;
    }
    let mut buf = vec![0u16; (bytes as usize).div_ceil(2)];
    let mut len = (buf.len() * 2) as u32;
    // SAFETY: `buf` holds `len` bytes; RegGetValueW writes at most that and
    // NUL-terminates REG_SZ data.
    let e = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            &subkey,
            &name,
            RRF_RT_REG_SZ,
            None,
            Some(buf.as_mut_ptr().cast()),
            Some(&mut len),
        )
    };
    if e.is_err() {
        return None;
    }
    let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    Some(String::from_utf16_lossy(&buf[..end]))
}

/// Names of the subkeys of `HKCU\<path>` (empty when it is missing).
pub(crate) fn subkeys(path: &str) -> Vec<String> {
    let path = HSTRING::from(path);
    let mut key = HKEY::default();
    // SAFETY: valid root, NUL-terminated path, `key` receives the handle.
    let e = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, &path, None, KEY_READ, &mut key) };
    if e.is_err() {
        return Vec::new();
    }
    let mut out = Vec::new();
    for i in 0.. {
        let mut name = [0u16; 256];
        let mut len = name.len() as u32;
        // SAFETY: `key` is open; `name` holds `len` UTF-16 units.
        let e = unsafe {
            RegEnumKeyExW(
                key,
                i,
                Some(PWSTR(name.as_mut_ptr())),
                &mut len,
                None,
                None,
                None,
                None,
            )
        };
        if e == ERROR_NO_MORE_ITEMS || e.is_err() {
            break;
        }
        out.push(String::from_utf16_lossy(&name[..len as usize]));
    }
    // SAFETY: closes the handle opened above, once.
    let _ = unsafe { RegCloseKey(key) };
    out
}

fn delete_tree(path: &str) -> Result<()> {
    let path = HSTRING::from(path);
    // SAFETY: valid root key and NUL-terminated subkey path. Deletes only
    // that subtree.
    let e = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &path) };
    if e == ERROR_FILE_NOT_FOUND {
        Ok(())
    } else {
        check(e)
    }
}

/// Whether the Windows 11 handler covers `t`. Packaged menus cannot
/// target drives, so drive entries stay classic verbs.
pub(crate) fn handler_covers(t: ShellTarget) -> bool {
    t != ShellTarget::Drives
}

/// Whether the Windows 11 handler replaces the classic verbs.
pub fn modern() -> bool {
    get_string(LIST_ROOT, MODERN_VALUE).as_deref() == Some("1")
}

/// The classic verb of one list entry, rebuilt from the list.
fn write_classic_from_list(t: ShellTarget, key: &str) -> Result<()> {
    let list = list_path(t, key);
    let (Some(label), Some(command)) = (get_string(&list, "Label"), get_string(&list, "Command"))
    else {
        return Ok(());
    };
    let icon = get_string(&list, "Icon").unwrap_or_default();
    write_classic(t, key, &label, &icon, &command)
}

fn write_classic(t: ShellTarget, key: &str, label: &str, icon: &str, command: &str) -> Result<()> {
    // Explorer does not see what the Store package writes to the registry.
    if crate::store::is_store() {
        return Ok(());
    }
    let (class, _) = class_of(t);
    let base = verb_path(class, key);
    set_string(&base, None, label)?;
    set_string(&base, Some("MUIVerb"), label)?;
    set_string(&base, Some("Icon"), icon)?;
    set_string(&base, Some("MultiSelectModel"), "Player")?;
    set_string(&format!("{base}\\command"), None, command)
}

/// Turn the Windows 11 handler mode on or off: on removes the classic verbs
/// of every listed entry, off writes them back from the list.
pub fn set_modern(on: bool) -> Result<()> {
    if on {
        set_string(LIST_ROOT, Some(MODERN_VALUE), "1")?;
    } else {
        let name = HSTRING::from(MODERN_VALUE);
        let root = HSTRING::from(LIST_ROOT);
        // SAFETY: valid root, NUL-terminated strings alive for the call.
        let e = unsafe { RegDeleteKeyValueW(HKEY_CURRENT_USER, &root, &name) };
        if e != ERROR_FILE_NOT_FOUND {
            check(e)?;
        }
    }
    for t in ALL_TARGETS.into_iter().filter(|&t| handler_covers(t)) {
        let (class, _) = class_of(t);
        for key in subkeys(&format!("{LIST_ROOT}\\{}", list_name(t))) {
            if valid_key(&key).is_err() {
                continue;
            }
            if on {
                delete_tree(&verb_path(class, &key))?;
            } else {
                write_classic_from_list(t, &key)?;
            }
        }
    }
    Ok(())
}

pub fn register(verb: &ShellVerb, targets: &[ShellTarget]) -> Result<()> {
    valid_key(&verb.key)?;
    let icon = format!("\"{}\",0", verb.exe.display());
    let modern = modern();
    for &t in targets {
        let (_, placeholder) = class_of(t);
        let command = command_line(verb, placeholder);
        let list = list_path(t, &verb.key);
        set_string(&list, Some("Label"), &verb.label)?;
        set_string(&list, Some("Icon"), &icon)?;
        set_string(&list, Some("Command"), &command)?;
        set_string(&list, Some("Exe"), &verb.exe.display().to_string())?;
        set_string(&list, Some("Args"), &args_line(verb))?;
        set_string(
            &list,
            Some("Multi"),
            if verb.multi_select { "1" } else { "0" },
        )?;
        if modern && handler_covers(t) {
            let (class, _) = class_of(t);
            delete_tree(&verb_path(class, &verb.key))?;
        } else {
            write_classic(t, &verb.key, &verb.label, &icon, &command)?;
        }
    }
    Ok(())
}

pub fn unregister(key: &str, targets: &[ShellTarget]) -> Result<()> {
    valid_key(key)?;
    for &t in targets {
        let (class, _) = class_of(t);
        delete_tree(&verb_path(class, key))?;
        delete_tree(&list_path(t, key))?;
    }
    Ok(())
}

pub fn is_registered(key: &str, targets: &[ShellTarget]) -> Result<bool> {
    valid_key(key)?;
    Ok(targets
        .iter()
        .all(|&t| get_string(&list_path(t, key), "Command").is_some()))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    #[test]
    fn command_line_quotes() {
        let v = ShellVerb {
            key: "K".into(),
            label: "L".into(),
            exe: PathBuf::from(r"C:\Program Files\Samtix\samtix-rename.exe"),
            args: vec!["--from-shell".into(), "a b".into()],
            multi_select: true,
        };
        assert_eq!(
            command_line(&v, "%1"),
            r#""C:\Program Files\Samtix\samtix-rename.exe" --from-shell "a b" "%1""#
        );
        assert!(command_line(&v, "%V").ends_with("\"%V\""));
    }

    #[test]
    fn rejects_odd_keys() {
        assert!(valid_key("SamtixRename").is_ok());
        assert!(valid_key("").is_err());
        assert!(valid_key("a\\b").is_err());
        assert!(unregister("..\\x", ALL).is_err());
    }

    const ALL: &[ShellTarget] = &[
        ShellTarget::Files,
        ShellTarget::Folders,
        ShellTarget::FolderBackground,
        ShellTarget::Drives,
    ];

    /// Writes a throw-away verb under HKCU and removes it again.
    #[test]
    fn register_and_unregister_roundtrip() {
        let key = format!("SamtixTest{}", std::process::id());
        let v = ShellVerb {
            key: key.clone(),
            label: "Samtix test".into(),
            exe: PathBuf::from(r"C:\nowhere\samtix-test.exe"),
            args: Vec::new(),
            multi_select: true,
        };
        // Removes the verb even if an assertion below panics.
        struct Cleanup(String);
        impl Drop for Cleanup {
            fn drop(&mut self) {
                let _ = unregister(&self.0, ALL);
            }
        }
        let _guard = Cleanup(key.clone());

        assert!(!is_registered(&key, ALL).expect("query"));
        register(&v, ALL).expect("register");
        assert!(is_registered(&key, ALL).expect("query"));
        register(&v, ALL).expect("register again (idempotent)");
        unregister(&key, ALL).expect("unregister");
        assert!(!is_registered(&key, ALL).expect("query"));
        // Removing twice is fine.
        unregister(&key, ALL).expect("second unregister");
    }
}
