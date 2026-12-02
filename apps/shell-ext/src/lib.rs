// COM wants DllGetClassObject / DllCanUnloadNow exported PRIVATE (not in
// the import library); rustc cannot say so, and the import library is never
// used, so the linker note is noise.
#![allow(linker_messages)]

//! `samtix_shell.dll`: the Samtix entry in the Windows 11 File Explorer
//! context menu. All code, including the exported `DllGetClassObject` and
//! `DllCanUnloadNow`, is in `samtix_platform` (`windows/shell_ext.rs`,
//! `shell-ext` feature), where the crate's `unsafe` lives; linking it is
//! enough to export them.

#[cfg(windows)]
extern crate samtix_platform as _;
