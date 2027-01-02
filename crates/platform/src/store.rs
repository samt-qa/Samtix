//! The Microsoft Store build (MSIX, `packaging/store`).
//!
//! The executables are the same as in the installer; they notice at run time
//! that they sit in the Store package and change what Windows does
//! differently there:
//! - registry and AppData writes go to a private copy, so settings live in
//!   the package's own `LocalState` folder ([`crate::config_dir`]);
//! - starting with Windows is a startup task from the manifest, not the `Run`
//!   key;
//! - the Explorer menu comes from the manifest, with no classic entries;
//! - updates come from the Store, and nothing restarts as administrator.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// `Identity Name` in `packaging/store/AppxManifest.xml`.
pub const PACKAGE_NAME: &str = "SamtSoftware.Samtix";

/// Package family name: the identity plus a hash of the Store publisher.
pub const PACKAGE_FAMILY: &str = "SamtSoftware.Samtix_w4gvyrej5ggb0";

/// `TaskId` of the startup task in the manifest.
pub const STARTUP_TASK_ID: &str = "SamtixStartup";

/// Whether this executable runs from the Store package.
pub fn is_store() -> bool {
    static STORE: OnceLock<bool> = OnceLock::new();
    *STORE.get_or_init(|| {
        cfg!(windows)
            && std::env::current_exe()
                .ok()
                .is_some_and(|e| e.parent().is_some_and(is_store_dir))
    })
}

/// Whether `dir` is the root of the Store package. Looks at the manifest next
/// to the executables and not at the process identity, so helpers get the
/// same answer whoever started them.
pub fn is_store_dir(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("AppxManifest.xml"))
        .is_ok_and(|m| m.contains(&format!("Name=\"{PACKAGE_NAME}\"")))
}

/// Settings folder of the Store build. Windows removes it with the app.
pub(crate) fn local_state() -> Option<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA").filter(|v| !v.is_empty())?;
    Some(
        PathBuf::from(base)
            .join("Packages")
            .join(PACKAGE_FAMILY)
            .join("LocalState"),
    )
}

/// Whether Windows started this process through the startup task.
pub fn started_at_sign_in() -> bool {
    is_store() && imp::started_at_sign_in()
}

/// Whether the user turned Samtix off in Windows' own startup list. Only
/// they can turn it on again, there.
pub fn startup_blocked() -> bool {
    is_store() && imp::startup_blocked()
}

#[cfg(windows)]
use crate::windows::store as imp;

#[cfg(not(windows))]
mod imp {
    pub fn started_at_sign_in() -> bool {
        false
    }
    pub fn startup_blocked() -> bool {
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tests_do_not_run_from_the_store() {
        assert!(!is_store());
        assert!(!startup_blocked());
        assert!(!started_at_sign_in());
    }

    #[test]
    fn store_folder_is_known_by_its_manifest() {
        let dir = std::env::temp_dir().join(format!("samtix-store-{}", std::process::id()));
        std::fs::create_dir_all(&dir).expect("temp dir");
        assert!(!is_store_dir(&dir));
        let manifest = dir.join("AppxManifest.xml");
        // The Windows 11 menu package is not the Store build.
        std::fs::write(&manifest, r#"<Identity Name="Samtix.ShellMenu" />"#).expect("write");
        assert!(!is_store_dir(&dir));
        std::fs::write(&manifest, r#"<Identity Name="SamtSoftware.Samtix" />"#).expect("write");
        assert!(is_store_dir(&dir));
        std::fs::remove_dir_all(&dir).expect("clean up");
    }

    /// The names here, the manifest and the handler must agree.
    #[test]
    fn manifest_matches_the_code() {
        let m = include_str!("../../../packaging/store/AppxManifest.xml");
        assert!(m.contains(&format!("Name=\"{PACKAGE_NAME}\"")));
        assert!(m.contains(&format!("TaskId=\"{STARTUP_TASK_ID}\"")));
        #[cfg(windows)]
        for id in [
            crate::windows::shell_ext::CLSID_STORE_ITEMS,
            crate::windows::shell_ext::CLSID_STORE_BACKGROUND,
        ] {
            let id = format!("{id:?}");
            assert_eq!(
                m.matches(&id).count(),
                if id.ends_with("B3") { 3 } else { 2 }
            );
        }
    }
}
