//! The Windows 11 context-menu handler (`samtix_shell.dll`, built by
//! `apps/shell-ext` with the `shell-ext` feature).
//!
//! Windows 11 lists only `IExplorerCommand` handlers of packaged apps in its
//! short menu. Samtix registers a sparse package (`packaging/shell`) whose
//! manifest points two COM classes at this DLL:
//! - [`CLSID_ITEMS`] for files and folders (packaged menus cannot target
//!   drives; drive entries stay classic verbs);
//! - [`CLSID_BACKGROUND`] for the empty area of an open folder.
//!
//! Each shows one "Samtix" entry with a submenu. The submenu lists what the
//! modules wrote to the Samtix verb list (`super::shell_menu::LIST_ROOT`),
//! so every module switch keeps working and the labels follow the UI
//! language: nothing in here knows about modules.
//!
//! The selection reaches [`Sub::Invoke`] whole: a verb marked `Multi` gets
//! every path in one launch (Bulk Rename), others one launch per item.

// Without the feature only the unit tests reach this code.
#![cfg_attr(not(feature = "shell-ext"), allow(dead_code))]

use std::os::windows::process::CommandExt;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::OnceLock;

use ::windows::Win32::Foundation::{
    CLASS_E_NOAGGREGATION, E_FAIL, E_NOTIMPL, E_POINTER, S_FALSE, S_OK,
};
use ::windows::Win32::System::Com::{CoTaskMemFree, IBindCtx, IClassFactory, IClassFactory_Impl};
use ::windows::Win32::System::SystemServices::{SFGAO_FILESYSTEM, SFGAO_FOLDER};
use ::windows::Win32::UI::Shell::{
    ECF_DEFAULT, ECF_HASSUBCOMMANDS, ECS_ENABLED, ECS_HIDDEN, IEnumExplorerCommand,
    IEnumExplorerCommand_Impl, IExplorerCommand, IExplorerCommand_Impl, IShellItemArray, SHStrDupW,
    SIGDN_FILESYSPATH,
};
use ::windows::core::{BOOL, GUID, HRESULT, HSTRING, IUnknown, Interface, PWSTR, Ref, implement};

use super::shell_menu::{ALL_TARGETS, LIST_ROOT, get_string, list_name, subkeys};
use crate::shell_menu::ShellTarget;

/// Files and folders. Also in `packaging/shell/AppxManifest.xml`.
pub const CLSID_ITEMS: GUID = GUID::from_u128(0x6f1c2b8e_2d4a_4e57_9a3c_51a7c0d2e9b1);
/// The empty area inside an open folder.
pub const CLSID_BACKGROUND: GUID = GUID::from_u128(0x6f1c2b8e_2d4a_4e57_9a3c_51a7c0d2e9b2);

/// The same two in the Microsoft Store package
/// (`packaging/store/AppxManifest.xml`), which can be installed next to the
/// GitHub version.
pub const CLSID_STORE_ITEMS: GUID = GUID::from_u128(0x6f1c2b8e_2d4a_4e57_9a3c_51a7c0d2e9b3);
pub const CLSID_STORE_BACKGROUND: GUID = GUID::from_u128(0x6f1c2b8e_2d4a_4e57_9a3c_51a7c0d2e9b4);

/// Longest command line handed to one launch (Windows allows 32767).
const MAX_COMMAND: usize = 30_000;
/// Most launches for one click on a verb that takes one item at a time.
const MAX_LAUNCHES: usize = 16;

// ---------------------------------------------------------------------------
// Pure parts (unit-tested)

/// Which list a selected path belongs to.
pub(crate) fn target_of(path: &str, is_folder: bool, background: bool) -> ShellTarget {
    if background {
        ShellTarget::FolderBackground
    } else if is_drive_root(path) {
        ShellTarget::Drives
    } else if is_folder {
        ShellTarget::Folders
    } else {
        ShellTarget::Files
    }
}

/// `C:\` (or `C:`).
fn is_drive_root(path: &str) -> bool {
    let b = path.as_bytes();
    (b.len() == 2 || (b.len() == 3 && (b[2] == b'\\' || b[2] == b'/')))
        && b[0].is_ascii_alphabetic()
        && b[1] == b':'
}

/// Split `paths` into groups whose quoted length stays under `max`.
pub(crate) fn chunks(paths: &[String], max: usize) -> Vec<Vec<String>> {
    let mut out: Vec<Vec<String>> = Vec::new();
    let mut len = 0;
    for p in paths {
        let add = p.len() + 3;
        match out.last_mut() {
            Some(cur) if len + add <= max => cur.push(p.clone()),
            _ => {
                out.push(vec![p.clone()]);
                len = 0;
            }
        }
        len += add;
    }
    out
}

// ---------------------------------------------------------------------------
// The verb list

/// One verb as the modules wrote it.
#[derive(Debug, Clone)]
struct Verb {
    label: String,
    icon: String,
    exe: String,
    args: String,
    multi: bool,
}

/// The Samtix folder when it is the Store package. Its path has the version
/// in it, so paths in the list are stale after an update until the runner
/// starts again.
fn store_dir() -> Option<&'static Path> {
    static DIR: OnceLock<Option<PathBuf>> = OnceLock::new();
    DIR.get_or_init(|| install_dir().filter(|d| crate::store::is_store_dir(d)))
        .as_deref()
}

/// `exe` moved to the folder `dir`.
fn in_dir(exe: &str, dir: &Path) -> Option<String> {
    Some(dir.join(Path::new(exe).file_name()?).display().to_string())
}

fn read_verb(t: ShellTarget, key: &str) -> Option<Verb> {
    let path = format!("{LIST_ROOT}\\{}\\{key}", list_name(t));
    let mut exe = get_string(&path, "Exe")?;
    let mut icon = get_string(&path, "Icon").unwrap_or_default();
    if let Some(dir) = store_dir() {
        exe = in_dir(&exe, dir)?;
        icon = format!("\"{exe}\",0");
    }
    Some(Verb {
        label: get_string(&path, "Label")?,
        icon,
        exe,
        args: get_string(&path, "Args").unwrap_or_default(),
        multi: get_string(&path, "Multi").as_deref() == Some("1"),
    })
}

/// Keys a handler can offer: every key of the lists it covers, in a stable
/// order.
fn keys_for(background: bool) -> Vec<String> {
    // The Store package cannot unregister its menu: the switch hides it.
    if store_dir().is_some() && !super::shell_menu::modern() {
        return Vec::new();
    }
    let mut keys = Vec::new();
    for t in ALL_TARGETS {
        if (t == ShellTarget::FolderBackground) != background
            || !super::shell_menu::handler_covers(t)
        {
            continue;
        }
        for k in subkeys(&format!("{LIST_ROOT}\\{}", list_name(t))) {
            if !keys.contains(&k) {
                keys.push(k);
            }
        }
    }
    keys.sort();
    keys
}

/// The selected items as (path, target). Items without a file-system path
/// (Control Panel, This PC...) make the whole selection unusable.
fn selection(
    items: Option<&IShellItemArray>,
    background: bool,
) -> Option<Vec<(String, ShellTarget)>> {
    let items = items?;
    // SAFETY: `items` is a live interface from Explorer.
    let count = unsafe { items.GetCount() }.ok()?;
    if count == 0 {
        return None;
    }
    let mut out = Vec::with_capacity(count as usize);
    for i in 0..count {
        // SAFETY: index is below the count Explorer just reported.
        let item = unsafe { items.GetItemAt(i) }.ok()?;
        // SAFETY: plain attribute query on a live item.
        let attrs = unsafe { item.GetAttributes(SFGAO_FOLDER | SFGAO_FILESYSTEM) }.ok()?;
        if (attrs & SFGAO_FILESYSTEM).0 == 0 {
            return None;
        }
        // SAFETY: on success the shell allocates the string with the COM
        // allocator; it is copied and freed right here.
        let path = unsafe {
            let p = item.GetDisplayName(SIGDN_FILESYSPATH).ok()?;
            let s = p.to_string().ok();
            CoTaskMemFree(Some(p.0 as *const _));
            s?
        };
        let folder = (attrs & SFGAO_FOLDER).0 != 0;
        out.push((path.clone(), target_of(&path, folder, background)));
    }
    Some(out)
}

/// The verb `key` when it applies to every selected item.
fn verb_for(key: &str, sel: &[(String, ShellTarget)]) -> Option<Verb> {
    let mut first = None;
    for (_, t) in sel {
        let v = read_verb(*t, key)?;
        first.get_or_insert(v);
    }
    first
}

fn dup(s: &str) -> ::windows::core::Result<PWSTR> {
    let h = HSTRING::from(s);
    // SAFETY: `h` is NUL-terminated and alive for the call; Explorer frees
    // the copy with CoTaskMemFree.
    unsafe { SHStrDupW(&h) }
}

/// Directory of this DLL (the Samtix install folder).
fn install_dir() -> Option<PathBuf> {
    use ::windows::Win32::Foundation::HMODULE;
    use ::windows::Win32::System::LibraryLoader::{
        GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS, GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
        GetModuleFileNameW, GetModuleHandleExW,
    };
    let mut module = HMODULE::default();
    // SAFETY: the address is a function of this DLL; UNCHANGED_REFCOUNT
    // means no FreeLibrary is owed.
    unsafe {
        GetModuleHandleExW(
            GET_MODULE_HANDLE_EX_FLAG_FROM_ADDRESS | GET_MODULE_HANDLE_EX_FLAG_UNCHANGED_REFCOUNT,
            ::windows::core::PCWSTR(install_dir as *const () as *const u16),
            &mut module,
        )
    }
    .ok()?;
    let mut buf = [0u16; 1024];
    // SAFETY: `buf` is writable for its length.
    let n = unsafe { GetModuleFileNameW(Some(module), &mut buf) } as usize;
    if n == 0 || n >= buf.len() {
        return None;
    }
    Some(
        Path::new(&String::from_utf16_lossy(&buf[..n]))
            .parent()?
            .to_path_buf(),
    )
}

fn launch(v: &Verb, paths: &[String]) {
    let start = |group: &[String]| {
        let mut c = Command::new(&v.exe);
        if !v.args.is_empty() {
            c.raw_arg(&v.args);
        }
        c.args(group);
        if let Err(e) = c.spawn() {
            tracing::warn!("samtix shell: cannot start {}: {e}", v.exe);
        }
    };
    if v.multi {
        for group in chunks(paths, MAX_COMMAND) {
            start(&group);
        }
    } else {
        for p in paths.iter().take(MAX_LAUNCHES) {
            start(std::slice::from_ref(p));
        }
    }
}

// ---------------------------------------------------------------------------
// COM objects

/// The "Samtix" entry.
#[implement(IExplorerCommand)]
struct Root {
    background: bool,
}

/// One submenu entry.
#[implement(IExplorerCommand)]
struct Sub {
    key: String,
    background: bool,
}

#[implement(IEnumExplorerCommand)]
struct SubList {
    items: Vec<String>,
    background: bool,
    next: std::sync::atomic::AtomicUsize,
}

impl IExplorerCommand_Impl for Root_Impl {
    fn GetTitle(&self, _items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        dup("Samtix")
    }

    fn GetIcon(&self, _items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        let dir = install_dir().ok_or(::windows::core::Error::from(E_FAIL))?;
        dup(&format!("\"{}\",0", dir.join("samtix.exe").display()))
    }

    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> ::windows::core::Result<GUID> {
        Ok(if self.background {
            CLSID_BACKGROUND
        } else {
            CLSID_ITEMS
        })
    }

    fn GetState(&self, items: Ref<IShellItemArray>, _slow: BOOL) -> ::windows::core::Result<u32> {
        let any = selection(items.as_ref(), self.background).is_some_and(|sel| {
            keys_for(self.background)
                .iter()
                .any(|k| verb_for(k, &sel).is_some())
        });
        Ok(if any { ECS_ENABLED.0 } else { ECS_HIDDEN.0 } as u32)
    }

    fn Invoke(
        &self,
        _items: Ref<IShellItemArray>,
        _ctx: Ref<IBindCtx>,
    ) -> ::windows::core::Result<()> {
        Ok(())
    }

    fn GetFlags(&self) -> ::windows::core::Result<u32> {
        Ok(ECF_HASSUBCOMMANDS.0 as u32)
    }

    fn EnumSubCommands(&self) -> ::windows::core::Result<IEnumExplorerCommand> {
        Ok(SubList {
            items: keys_for(self.background),
            background: self.background,
            next: 0.into(),
        }
        .into())
    }
}

impl IExplorerCommand_Impl for Sub_Impl {
    fn GetTitle(&self, items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        let label = selection(items.as_ref(), self.background)
            .and_then(|sel| verb_for(&self.key, &sel))
            .map(|v| v.label)
            .unwrap_or_else(|| self.key.clone());
        dup(&label)
    }

    fn GetIcon(&self, items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        let icon = selection(items.as_ref(), self.background)
            .and_then(|sel| verb_for(&self.key, &sel))
            .map(|v| v.icon)
            .filter(|i| !i.is_empty())
            .ok_or(::windows::core::Error::from(E_NOTIMPL))?;
        dup(&icon)
    }

    fn GetToolTip(&self, _items: Ref<IShellItemArray>) -> ::windows::core::Result<PWSTR> {
        Err(E_NOTIMPL.into())
    }

    fn GetCanonicalName(&self) -> ::windows::core::Result<GUID> {
        Err(E_NOTIMPL.into())
    }

    fn GetState(&self, items: Ref<IShellItemArray>, _slow: BOOL) -> ::windows::core::Result<u32> {
        let ok = selection(items.as_ref(), self.background)
            .is_some_and(|sel| verb_for(&self.key, &sel).is_some());
        Ok(if ok { ECS_ENABLED.0 } else { ECS_HIDDEN.0 } as u32)
    }

    fn Invoke(
        &self,
        items: Ref<IShellItemArray>,
        _ctx: Ref<IBindCtx>,
    ) -> ::windows::core::Result<()> {
        let sel = selection(items.as_ref(), self.background)
            .ok_or(::windows::core::Error::from(E_FAIL))?;
        let verb = verb_for(&self.key, &sel).ok_or(::windows::core::Error::from(E_FAIL))?;
        let paths: Vec<String> = sel.into_iter().map(|(p, _)| p).collect();
        launch(&verb, &paths);
        Ok(())
    }

    fn GetFlags(&self) -> ::windows::core::Result<u32> {
        Ok(ECF_DEFAULT.0 as u32)
    }

    fn EnumSubCommands(&self) -> ::windows::core::Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

impl IEnumExplorerCommand_Impl for SubList_Impl {
    fn Next(&self, celt: u32, out: *mut Option<IExplorerCommand>, fetched: *mut u32) -> HRESULT {
        use std::sync::atomic::Ordering;
        if out.is_null() {
            return E_POINTER;
        }
        let mut n = 0u32;
        while n < celt {
            let i = self.next.fetch_add(1, Ordering::Relaxed);
            let Some(key) = self.items.get(i) else { break };
            let cmd: IExplorerCommand = Sub {
                key: key.clone(),
                background: self.background,
            }
            .into();
            // SAFETY: Explorer passes an array of `celt` slots; `n < celt`.
            unsafe { out.add(n as usize).write(Some(cmd)) };
            n += 1;
        }
        if !fetched.is_null() {
            // SAFETY: non-null out pointer from the caller.
            unsafe { fetched.write(n) };
        }
        if n == celt { S_OK } else { S_FALSE }
    }

    fn Skip(&self, celt: u32) -> ::windows::core::Result<()> {
        self.next
            .fetch_add(celt as usize, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn Reset(&self) -> ::windows::core::Result<()> {
        self.next.store(0, std::sync::atomic::Ordering::Relaxed);
        Ok(())
    }

    fn Clone(&self) -> ::windows::core::Result<IEnumExplorerCommand> {
        Err(E_NOTIMPL.into())
    }
}

#[implement(IClassFactory)]
struct Factory {
    background: bool,
}

impl IClassFactory_Impl for Factory_Impl {
    fn CreateInstance(
        &self,
        outer: Ref<IUnknown>,
        riid: *const GUID,
        ppv: *mut *mut core::ffi::c_void,
    ) -> ::windows::core::Result<()> {
        if ppv.is_null() || riid.is_null() {
            return Err(E_POINTER.into());
        }
        // SAFETY: checked non-null above; COM wants it cleared on failure.
        unsafe { ppv.write(std::ptr::null_mut()) };
        if outer.is_some() {
            return Err(CLASS_E_NOAGGREGATION.into());
        }
        let cmd: IExplorerCommand = Root {
            background: self.background,
        }
        .into();
        // SAFETY: `riid` and `ppv` are valid per the checks above.
        unsafe { cmd.query(riid, ppv) }.ok()
    }

    fn LockServer(&self, _lock: BOOL) -> ::windows::core::Result<()> {
        Ok(())
    }
}

/// COM entry point of `samtix_shell.dll`.
///
/// # Safety
/// Called by COM with valid pointers (`ppv` may be checked for null).
#[cfg(feature = "shell-ext")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllGetClassObject(
    rclsid: *const GUID,
    riid: *const GUID,
    ppv: *mut *mut core::ffi::c_void,
) -> HRESULT {
    if rclsid.is_null() || riid.is_null() || ppv.is_null() {
        return E_POINTER;
    }
    // SAFETY: checked non-null; COM wants `*ppv` cleared on failure.
    unsafe { ppv.write(std::ptr::null_mut()) };
    // SAFETY: non-null pointer from COM to a GUID.
    let clsid = unsafe { *rclsid };
    let background = if clsid == CLSID_ITEMS || clsid == CLSID_STORE_ITEMS {
        false
    } else if clsid == CLSID_BACKGROUND || clsid == CLSID_STORE_BACKGROUND {
        true
    } else {
        return ::windows::Win32::Foundation::CLASS_E_CLASSNOTAVAILABLE;
    };
    let factory: IClassFactory = Factory { background }.into();
    // SAFETY: `riid` and `ppv` are valid per the checks above.
    unsafe { factory.query(riid, ppv) }
}

/// Explorer may unload the DLL whenever it likes; objects keep no global
/// state, but staying loaded is cheap and avoids reloads on every menu.
///
/// # Safety
/// No pointers involved.
#[cfg(feature = "shell-ext")]
#[unsafe(no_mangle)]
pub unsafe extern "system" fn DllCanUnloadNow() -> HRESULT {
    S_FALSE
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn targets_of_paths() {
        assert_eq!(target_of(r"C:\", true, false), ShellTarget::Drives);
        assert_eq!(target_of("D:", true, false), ShellTarget::Drives);
        assert_eq!(target_of(r"C:\Users", true, false), ShellTarget::Folders);
        assert_eq!(target_of(r"C:\a.txt", false, false), ShellTarget::Files);
        assert_eq!(
            target_of(r"C:\Users", true, true),
            ShellTarget::FolderBackground
        );
    }

    #[test]
    fn listed_programs_follow_the_package_folder() {
        assert_eq!(
            in_dir(r"C:\old 1.0\samtix-rename.exe", Path::new(r"C:\new 1.1")).as_deref(),
            Some(r"C:\new 1.1\samtix-rename.exe")
        );
    }

    #[test]
    fn chunks_stay_under_the_limit() {
        let paths: Vec<String> = (0..10).map(|i| format!("C:\\folder\\{i:04}")).collect();
        let groups = chunks(&paths, 40);
        assert!(groups.len() > 1);
        assert_eq!(groups.concat(), paths);
        for g in &groups {
            assert!(g.iter().map(|p| p.len() + 3).sum::<usize>() <= 40);
        }
        assert_eq!(chunks(&paths, 10_000).len(), 1);
        assert!(chunks(&[], 100).is_empty());
    }

    /// The registered handler (through COM, the way Explorer reaches it)
    /// lists the Samtix verbs for a folder. Needs the menu package
    /// registered (`modern_menu::install`, or Developer Mode), or the Store
    /// package with `SAMTIX_STORE` set.
    #[test]
    #[ignore = "live: needs the Samtix menu package registered"]
    fn live_handler_lists_verbs() {
        use ::windows::Win32::System::Com::{
            CLSCTX_ALL, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
        };
        use ::windows::Win32::UI::Shell::{
            IShellItem, SHCreateItemFromParsingName, SHCreateShellItemArrayFromShellItem,
        };

        let dir = std::env::temp_dir();
        let title = |p: PWSTR| {
            // SAFETY: a CoTaskMem string from the handler, copied then freed.
            unsafe {
                let s = p.to_string().unwrap_or_default();
                CoTaskMemFree(Some(p.0 as *const _));
                s
            }
        };
        // SAFETY: test thread, STA like Explorer; all interfaces are used on
        // this thread only.
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            let item: IShellItem =
                SHCreateItemFromParsingName(&HSTRING::from(dir.as_os_str()), None).expect("item");
            let items: IShellItemArray = SHCreateShellItemArrayFromShellItem(&item).expect("array");
            let ids = if std::env::var_os("SAMTIX_STORE").is_some() {
                [CLSID_STORE_ITEMS, CLSID_STORE_BACKGROUND]
            } else {
                [CLSID_ITEMS, CLSID_BACKGROUND]
            };
            for clsid in ids {
                let root: IExplorerCommand =
                    CoCreateInstance(&clsid, None, CLSCTX_ALL).expect("handler registered");
                assert_eq!(title(root.GetTitle(&items).expect("title")), "Samtix");
                let state = root.GetState(&items, true).expect("state");
                let list = root.EnumSubCommands().expect("subcommands");
                let mut shown = Vec::new();
                loop {
                    let mut one = [None];
                    let mut n = 0;
                    let _ = list.Next(&mut one, Some(&mut n));
                    let Some(cmd) = one[0].take().filter(|_| n == 1) else {
                        break;
                    };
                    if cmd.GetState(&items, true).expect("state") == ECS_ENABLED.0 as u32 {
                        shown.push(title(cmd.GetTitle(&items).expect("title")));
                    }
                }
                eprintln!("{clsid:?}: state {state}, entries {shown:?}");
                assert_eq!(state == ECS_ENABLED.0 as u32, !shown.is_empty());
            }
        }
    }
}
