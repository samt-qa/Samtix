//! Classic Explorer context-menu verb in `HKCU\Software\Classes` (per user,
//! no admin). PowerToys registers PowerRename as a COM shell extension
//! (`src/modules/powerrename/dll/`); a static verb is the lighter first step.
//!
//! `MultiSelectModel=Player` lifts the 15-item limit of the default
//! `Document` model so the verb stays visible for large selections. Explorer
//! may still start one process per selected item; the rename window merges
//! those launches into one window (single-instance forwarding).

use ::windows::Win32::Foundation::{ERROR_FILE_NOT_FOUND, WIN32_ERROR};
use ::windows::Win32::System::Registry::{
    HKEY_CURRENT_USER, REG_SZ, RRF_RT_REG_SZ, RegDeleteTreeW, RegGetValueW, RegSetKeyValueW,
};
use ::windows::core::{HSTRING, PCWSTR};

use crate::shell_menu::{ShellTarget, ShellVerb};
use crate::{PlatformError, Result};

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

/// Quote one command-line argument for `CommandLineToArgvW` rules.
fn quote(arg: &str) -> String {
    if !arg.is_empty() && !arg.contains([' ', '\t', '"']) {
        return arg.to_owned();
    }
    format!("\"{}\"", arg.replace('"', "\\\""))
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

pub fn register(verb: &ShellVerb, targets: &[ShellTarget]) -> Result<()> {
    valid_key(&verb.key)?;
    let icon = format!("\"{}\",0", verb.exe.display());
    for &t in targets {
        let (class, placeholder) = class_of(t);
        let command = command_line(verb, placeholder);
        let base = verb_path(class, &verb.key);
        set_string(&base, None, &verb.label)?;
        set_string(&base, Some("MUIVerb"), &verb.label)?;
        set_string(&base, Some("Icon"), &icon)?;
        set_string(&base, Some("MultiSelectModel"), "Player")?;
        set_string(&format!("{base}\\command"), None, &command)?;
    }
    Ok(())
}

pub fn unregister(key: &str, targets: &[ShellTarget]) -> Result<()> {
    valid_key(key)?;
    for &t in targets {
        let (class, _) = class_of(t);
        let path = HSTRING::from(verb_path(class, key));
        // SAFETY: valid root key and NUL-terminated subkey path. Deletes only
        // the verb's own subtree.
        let e = unsafe { RegDeleteTreeW(HKEY_CURRENT_USER, &path) };
        if e != ERROR_FILE_NOT_FOUND {
            check(e)?;
        }
    }
    Ok(())
}

pub fn is_registered(key: &str, targets: &[ShellTarget]) -> Result<bool> {
    valid_key(key)?;
    let mut all = true;
    for &t in targets {
        let (class, _) = class_of(t);
        let path = HSTRING::from(format!("{}\\command", verb_path(class, key)));
        // SAFETY: size-only query of the default value (no data buffer);
        // strings are valid for the call.
        let e = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                &path,
                PCWSTR::null(),
                RRF_RT_REG_SZ,
                None,
                None,
                None,
            )
        };
        if e == ERROR_FILE_NOT_FOUND {
            all = false;
        } else {
            check(e)?;
        }
    }
    Ok(all)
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
