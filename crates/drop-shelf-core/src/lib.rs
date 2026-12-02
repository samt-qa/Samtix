//! Pure logic of the Drop Shelf ("درج الإفلات"), shared by the runner module
//! and the platform layer:
//!
//! - [`config`]: the module settings, parsed leniently field by field;
//! - [`shake`]: recognizing a "shake" of the mouse while something is dragged;
//! - [`shelf`]: the list of parked items (references and stored copies);
//! - [`naming`]: safe file names for things that are not files yet (text,
//!   links, images, virtual files);
//! - [`cleanup`]: which entries of the shelf folder may be deleted.
//!
//! Nothing here touches the OS, so every rule is unit-tested on any machine.

pub mod cleanup;
pub mod config;
pub mod naming;
pub mod shake;
pub mod shelf;

pub use config::{DEFAULT_HOTKEY, DropShelfConfig};
pub use shake::{DragTracker, Sensitivity, ShakeDetector, ShakeParams};
pub use shelf::{Item, Shelf};
