//! Short alert sounds (the timer bell).

/// Play the system alarm sound without blocking. Does nothing where sound
/// is not supported yet.
pub fn play_alert() {
    #[cfg(windows)]
    crate::windows::sound::play_alert();
}
