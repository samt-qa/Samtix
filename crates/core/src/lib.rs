//! Samtix core: everything that does not depend on an operating system.
//!
//! This crate must stay free of OS-specific dependencies so that it builds and
//! behaves identically on Windows, Linux and macOS.
#![forbid(unsafe_code)]

pub mod brand;
pub mod hotkey;
pub mod i18n;
pub mod ipc;
pub mod module;
pub mod settings;

pub use module::{HotkeyBinding, Module, ModuleContext, Os, TrayAction};
