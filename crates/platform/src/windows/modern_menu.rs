//! Registering the sparse package that puts `samtix_shell.dll` in the
//! Windows 11 short context menu (see `super::shell_ext` and
//! `packaging/shell/AppxManifest.xml`).
//!
//! The package holds only the manifest and a logo; its "external location"
//! is the Samtix folder, where the DLL and the executables live. Windows
//! accepts it in two ways, both per user and without administrator rights:
//! - `samtix-shell.msix`, signed by the release pipeline (SignPath; see
//!   `docs/signing.md`);
//! - the loose manifest in `shell\AppxManifest.xml`, registered in
//!   Developer Mode (local builds, or until the release is signed).
//!
//! Unsigned packages (Microsoft's "unsigned namespace" OID) are not an
//! option: Windows refuses them when they declare an application, and a
//! context-menu handler must.

use std::path::{Path, PathBuf};

use ::windows::Foundation::Uri;
use ::windows::Management::Deployment::{
    AddPackageOptions, DeploymentResult, PackageManager, RegisterPackageOptions,
};
use ::windows::Win32::System::Registry::{HKEY_LOCAL_MACHINE, RRF_RT_REG_DWORD, RegGetValueW};
use ::windows::core::{HSTRING, w};

use super::shell_menu::{self, LIST_ROOT};
use crate::shell_menu::modern_menu::Status;
use crate::{PlatformError, Result};

/// `Identity Name` in the manifest.
pub const PACKAGE_NAME: &str = "Samtix.ShellMenu";

/// The signed package, next to the executables.
pub const MSIX_FILE: &str = "samtix-shell.msix";
/// The loose manifest for Developer Mode, next to the executables.
pub const LOOSE_MANIFEST: &str = "shell\\AppxManifest.xml";
/// The handler DLL, next to the executables.
pub const DLL_FILE: &str = "samtix_shell.dll";

/// Under `LIST_ROOT`: the folder the package was registered for.
const DIR_VALUE: &str = "PackageDir";

fn os(e: ::windows::core::Error) -> PlatformError {
    PlatformError::Os(e.message())
}

fn file_uri(path: &Path) -> Result<Uri> {
    let p = path.display().to_string().replace('\\', "/");
    Uri::CreateUri(&HSTRING::from(format!("file:///{p}"))).map_err(os)
}

/// Version the package of this build carries (`x.y.z.0`).
pub fn expected_version() -> String {
    let v = env!("CARGO_PKG_VERSION");
    let core = v.split(['-', '+']).next().unwrap_or(v);
    format!("{core}.0")
}

/// (full name, version) of each registered version for the current user.
fn installed() -> Result<Vec<(String, String)>> {
    let pm = PackageManager::new().map_err(os)?;
    // The publisher (and so the family name) differs between the signed and
    // the Developer Mode package; look it up by name.
    let all = pm
        .FindPackagesByUserSecurityId(&HSTRING::new())
        .map_err(os)?;
    let mut out = Vec::new();
    for p in all {
        let Ok(id) = p.Id() else { continue };
        if id.Name().map(|n| n == PACKAGE_NAME) != Ok(true) {
            continue;
        }
        let v = id.Version().map_err(os)?;
        out.push((
            String::from_utf16_lossy(&id.FullName().map_err(os)?),
            format!("{}.{}.{}.{}", v.Major, v.Minor, v.Build, v.Revision),
        ));
    }
    Ok(out)
}

/// Version of the registered package, if any.
pub fn installed_version() -> Result<Option<String>> {
    Ok(installed()?.into_iter().next().map(|(_, v)| v))
}

/// Whether Windows "Developer Mode" is on (loose packages allowed).
pub fn developer_mode() -> bool {
    let mut value = 0u32;
    let mut size = size_of::<u32>() as u32;
    // SAFETY: DWORD-sized out buffer with its size; literal key/value names.
    let e = unsafe {
        RegGetValueW(
            HKEY_LOCAL_MACHINE,
            w!("SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\AppModelUnlock"),
            w!("AllowDevelopmentWithoutDevLicense"),
            RRF_RT_REG_DWORD,
            None,
            Some(std::ptr::from_mut(&mut value).cast()),
            Some(&mut size),
        )
    };
    e.is_ok() && value == 1
}

fn check(result: DeploymentResult) -> Result<()> {
    let code = result.ExtendedErrorCode().map_err(os)?;
    if code.is_err() {
        let text = String::from_utf16_lossy(&result.ErrorText().map_err(os)?);
        return Err(PlatformError::Os(format!("{} ({code:?})", text.trim())));
    }
    Ok(())
}

fn deployment_error(e: ::windows::core::Error) -> PlatformError {
    PlatformError::Os(format!("Samtix menu package: {}", e.message()))
}

/// Add (or update) the signed package `msix`, pointing at `dir`.
pub fn install(msix: &Path, dir: &Path) -> Result<()> {
    let pm = PackageManager::new().map_err(os)?;
    let opts = AddPackageOptions::new().map_err(os)?;
    opts.SetExternalLocationUri(&file_uri(dir)?).map_err(os)?;
    opts.SetForceUpdateFromAnyVersion(true).map_err(os)?;
    // Explorer keeps the DLL loaded; finish once it lets go.
    opts.SetDeferRegistrationWhenPackagesAreInUse(true)
        .map_err(os)?;
    let result = pm
        .AddPackageByUriAsync(&file_uri(msix)?, &opts)
        .map_err(os)?
        .join()
        .map_err(deployment_error)?;
    check(result)
}

/// Register the loose manifest (Developer Mode only), pointing at `dir`.
pub fn register_loose(manifest: &Path, dir: &Path) -> Result<()> {
    let pm = PackageManager::new().map_err(os)?;
    let opts = RegisterPackageOptions::new().map_err(os)?;
    opts.SetExternalLocationUri(&file_uri(dir)?).map_err(os)?;
    opts.SetDeveloperMode(true).map_err(os)?;
    opts.SetForceUpdateFromAnyVersion(true).map_err(os)?;
    opts.SetDeferRegistrationWhenPackagesAreInUse(true)
        .map_err(os)?;
    let result = pm
        .RegisterPackageByUriAsync(&file_uri(manifest)?, &opts)
        .map_err(os)?
        .join()
        .map_err(deployment_error)?;
    check(result)
}

/// Remove every registered version. Nothing registered is not an error.
pub fn remove() -> Result<()> {
    let pm = PackageManager::new().map_err(os)?;
    for (full, _) in installed()? {
        let result = pm
            .RemovePackageAsync(&HSTRING::from(full))
            .map_err(os)?
            .join()
            .map_err(deployment_error)?;
        check(result)?;
    }
    Ok(())
}

fn registered_dir() -> Option<PathBuf> {
    shell_menu::get_string(LIST_ROOT, DIR_VALUE).map(PathBuf::from)
}

/// Make the Windows 11 menu match `want` for the Samtix folder `dir`:
/// register (or update) the package and hide the classic verbs, or remove
/// it and bring the classic verbs back. Any failure leaves the classic
/// verbs in place.
///
/// In the Store build the menu is part of the app's own package: nothing is
/// registered, and the handler shows its entry while the setting is on.
pub fn sync(want: bool, dir: &Path) -> Result<Status> {
    if crate::store::is_store() {
        shell_menu::set_modern(want)?;
        return Ok(if want { Status::Active } else { Status::Off });
    }
    if !want {
        shell_menu::set_modern(false)?;
        remove()?;
        return Ok(Status::Off);
    }
    let dll = dir.join(DLL_FILE);
    if !dll.exists() {
        shell_menu::set_modern(false)?;
        return Ok(Status::Unavailable(format!("{} not found", dll.display())));
    }
    let current = installed_version()?;
    let fresh = current.as_deref() == Some(expected_version().as_str())
        && registered_dir().as_deref() == Some(dir);
    if !fresh {
        let msix = dir.join(MSIX_FILE);
        let loose = dir.join(LOOSE_MANIFEST);
        let attempt = || {
            if msix.exists() {
                install(&msix, dir).or_else(|e| {
                    if developer_mode() && loose.exists() {
                        register_loose(&loose, dir)
                    } else {
                        Err(e)
                    }
                })
            } else if developer_mode() && loose.exists() {
                register_loose(&loose, dir)
            } else {
                Err(PlatformError::Os(
                    "no signed menu package; turn on Developer Mode to use the loose one".into(),
                ))
            }
        };
        // A registration left by another copy (moved folder, deleted build)
        // can block the new one: remove it and try once more.
        let result = attempt().or_else(|e| {
            if current.is_some() {
                remove()?;
                attempt()
            } else {
                Err(e)
            }
        });
        if let Err(e) = result {
            shell_menu::set_modern(false)?;
            return Ok(Status::Unavailable(e.to_string()));
        }
        shell_menu::set_value(LIST_ROOT, DIR_VALUE, &dir.display().to_string())?;
    }
    shell_menu::set_modern(true)?;
    Ok(Status::Active)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expected_version_has_four_parts() {
        let v = expected_version();
        assert_eq!(v.split('.').count(), 4, "{v}");
        assert!(v.ends_with(".0"));
    }
}
