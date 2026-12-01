//! Screen color picker overlay (Color Picker module, Phase 3).
//!
//! Behaviour ported from PowerToys `src/modules/colorPicker/ColorPickerUI/`:
//! `Mouse/MouseHook.cs` + `Keyboard/KeyboardMonitor.cs` (global low-level
//! hooks only while picking; left click picks, right click / Esc cancel, the
//! wheel zooms), `Helpers/ZoomWindowHelper.cs` (magnifier levels, pixel grid
//! from 4× upwards), `Mouse/MouseInfoProvider.cs` (follow the cursor, refresh
//! capped by the display rate) and `Helpers/WindowCaptureExclusionHelper.cs`
//! (the overlay never captures itself).
//!
//! The overlay is native (a layered Win32 window on Windows), never a WebView.
//! Nothing runs while the picker is closed: no window, hook or timer exists.
//! Text and formats come from the caller through [`PickerOptions::label`], so
//! this crate stays free of color logic.

use crate::{Point, Rect, Result};

/// What the badge shows for a color.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct PickerLabel {
    /// The value in the default format, e.g. `#8A1538`.
    pub value: String,
    /// Approximate color name, already localized; `None` hides the line.
    pub name: Option<String>,
}

/// How a picking session ended.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PickerOutcome {
    /// The user clicked; the color under the cursor as `0xRRGGBB`.
    Picked(u32),
    /// Esc, right click, or [`cancel`].
    Cancelled,
}

/// Callbacks run on the thread that called [`start`] (the runner's UI
/// thread), from its message loop.
pub struct PickerOptions {
    /// Called whenever the color under the cursor changes.
    pub label: Box<dyn Fn(u32) -> PickerLabel>,
    /// Called once when the session ends, after the overlay is gone.
    pub on_finish: Box<dyn FnOnce(PickerOutcome)>,
    /// Lay the badge out right-to-left (Arabic UI).
    pub rtl: bool,
}

impl std::fmt::Debug for PickerOptions {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("PickerOptions")
            .field("rtl", &self.rtl)
            .finish_non_exhaustive()
    }
}

/// Show the picker at the cursor. Returns at once; the session runs inside
/// the caller's message loop. Does nothing if a session is already open.
pub fn start(options: PickerOptions) -> Result<()> {
    imp::start(options)
}

/// Whether a picking session is open on this thread.
pub fn is_active() -> bool {
    imp::is_active()
}

/// Close an open session as if the user pressed Esc.
pub fn cancel() {
    imp::cancel();
}

/// Put plain text on the clipboard.
pub fn set_clipboard_text(text: &str) -> Result<()> {
    imp::set_clipboard_text(text)
}

#[cfg(windows)]
use crate::windows::color_picker as imp;

#[cfg(not(windows))]
mod imp {
    //! Not implemented on this OS yet.
    use super::PickerOptions;
    use crate::{PlatformError, Result};

    pub fn start(_options: PickerOptions) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
    pub fn is_active() -> bool {
        false
    }
    pub fn cancel() {}
    pub fn set_clipboard_text(_text: &str) -> Result<()> {
        Err(PlatformError::Unsupported)
    }
}

// ---------------------------------------------------------------------------
// Layout (pure, shared by every OS implementation and unit-tested).
// ---------------------------------------------------------------------------

/// Sizes in device-independent pixels (scaled by the monitor DPI).
pub mod metrics {
    /// Gap between the cursor hotspot and the badge.
    pub const CURSOR_GAP: i32 = 20;
    /// Gap between the magnifier and the badge.
    pub const LOUPE_GAP: i32 = 8;
    /// Inner size of the magnifier.
    pub const LOUPE_SIZE: i32 = 154;
    /// Highest wheel zoom level; level 0 hides the magnifier.
    pub const MAX_ZOOM: u32 = 4;
    /// Size of one magnified screen pixel per zoom level (index = level).
    pub const CELL: [i32; 5] = [1, 6, 10, 14, 22];
    /// Grid lines are drawn from this cell size up (PowerToys: zoom ≥ 4×).
    pub const GRID_MIN_CELL: i32 = 8;
}

/// Scale a DIP length to physical pixels for `dpi`.
pub fn scale(v: i32, dpi: u32) -> i32 {
    ((i64::from(v) * i64::from(dpi) + 48) / 96) as i32
}

/// Number of screen pixels shown across the magnifier at `level` (odd, so
/// the cursor pixel sits in the middle), and the size of one cell.
pub fn loupe_grid(level: u32, dpi: u32) -> (i32, i32) {
    let level = level.min(metrics::MAX_ZOOM) as usize;
    let cell = scale(metrics::CELL[level], dpi).max(1);
    let mut n = (scale(metrics::LOUPE_SIZE, dpi) / cell).max(1);
    if n % 2 == 0 {
        n -= 1;
    }
    (n, cell)
}

/// Where the overlay goes for one frame (physical pixels).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Placement {
    /// The whole overlay window.
    pub window: Rect,
    /// The badge, relative to `window`.
    pub card: Rect,
    /// The magnifier, relative to `window` (`None` at zoom level 0).
    pub loupe: Option<Rect>,
}

fn clamp_into(r: Rect, bounds: Rect) -> Rect {
    let x = r.x.min(bounds.x + bounds.width - r.width).max(bounds.x);
    let y = r.y.min(bounds.y + bounds.height - r.height).max(bounds.y);
    Rect { x, y, ..r }
}

/// Place the badge (`card` size) and the optional magnifier (`loupe` size)
/// around `cursor`, keeping everything inside `monitor`.
///
/// Without magnifier the badge sits below-right of the cursor (below-left in
/// RTL) and flips to the other side near an edge. With the magnifier, it is
/// centred on the cursor and the badge goes underneath (or above, near the
/// bottom edge).
pub fn place(
    cursor: Point,
    card: (i32, i32),
    loupe: Option<i32>,
    monitor: Rect,
    gap: i32,
    rtl: bool,
) -> Placement {
    let (cw, ch) = card;
    match loupe {
        None => {
            let right = cursor.x + gap;
            let left = cursor.x - gap - cw;
            let fits_right = right + cw <= monitor.x + monitor.width;
            let fits_left = left >= monitor.x;
            let x = match (rtl, fits_right, fits_left) {
                (false, true, _) | (true, true, false) => right,
                _ => left,
            };
            let below = cursor.y + gap;
            let y = if below + ch <= monitor.y + monitor.height {
                below
            } else {
                cursor.y - gap - ch
            };
            let window = clamp_into(
                Rect {
                    x,
                    y,
                    width: cw,
                    height: ch,
                },
                monitor,
            );
            Placement {
                window,
                card: Rect {
                    x: 0,
                    y: 0,
                    width: cw,
                    height: ch,
                },
                loupe: None,
            }
        }
        Some(ls) => {
            let width = ls.max(cw);
            let height = ls + gap + ch;
            let lx = cursor.x - ls / 2;
            let ly = cursor.y - ls / 2;
            let card_below = ly + ls + gap + ch <= monitor.y + monitor.height;
            let (wy, loupe_y, card_y) = if card_below {
                (ly, 0, ls + gap)
            } else {
                (ly - gap - ch, ch + gap, 0)
            };
            let wx = lx - (width - ls) / 2;
            let window = clamp_into(
                Rect {
                    x: wx,
                    y: wy,
                    width,
                    height,
                },
                monitor,
            );
            Placement {
                window,
                card: Rect {
                    x: (width - cw) / 2,
                    y: card_y,
                    width: cw,
                    height: ch,
                },
                loupe: Some(Rect {
                    x: (width - ls) / 2,
                    y: loupe_y,
                    width: ls,
                    height: ls,
                }),
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const MON: Rect = Rect {
        x: 0,
        y: 0,
        width: 1920,
        height: 1080,
    };

    #[test]
    fn dpi_scaling() {
        assert_eq!(scale(20, 96), 20);
        assert_eq!(scale(20, 144), 30);
        assert_eq!(scale(154, 120), 193);
    }

    #[test]
    fn loupe_grid_is_odd_and_fits() {
        for dpi in [96, 120, 144, 192] {
            for level in 1..=metrics::MAX_ZOOM {
                let (n, cell) = loupe_grid(level, dpi);
                assert_eq!(n % 2, 1, "level {level} dpi {dpi}");
                assert!(n * cell <= scale(metrics::LOUPE_SIZE, dpi));
            }
            // Deeper zoom shows fewer, larger pixels.
            assert!(loupe_grid(1, dpi).0 > loupe_grid(4, dpi).0);
        }
    }

    #[test]
    fn badge_follows_cursor_and_flips_at_edges() {
        let p = place(Point { x: 100, y: 100 }, (120, 40), None, MON, 20, false);
        assert_eq!((p.window.x, p.window.y), (120, 120));
        // Near the bottom-right corner it moves to the top-left side.
        let p = place(Point { x: 1910, y: 1070 }, (120, 40), None, MON, 20, false);
        assert_eq!((p.window.x, p.window.y), (1910 - 20 - 120, 1070 - 20 - 40));
        // RTL prefers the left side.
        let p = place(Point { x: 500, y: 100 }, (120, 40), None, MON, 20, true);
        assert_eq!(p.window.x, 500 - 20 - 120);
        // ...unless there is no room.
        let p = place(Point { x: 10, y: 100 }, (120, 40), None, MON, 20, true);
        assert_eq!(p.window.x, 30);
    }

    #[test]
    fn loupe_is_centred_on_cursor() {
        let p = place(
            Point { x: 500, y: 500 },
            (120, 40),
            Some(155),
            MON,
            8,
            false,
        );
        let l = p.loupe.expect("loupe");
        assert_eq!(p.window.x + l.x + l.width / 2, 500);
        assert_eq!(p.window.y + l.y + l.height / 2, 500);
        assert!(p.card.y > l.y, "badge under the loupe");
        // Near the bottom the badge moves above.
        let p = place(
            Point { x: 500, y: 1040 },
            (120, 40),
            Some(155),
            MON,
            8,
            false,
        );
        let l = p.loupe.expect("loupe");
        assert!(p.card.y < l.y);
        assert!(p.window.y + p.window.height <= 1080);
    }

    #[test]
    fn stays_on_negative_monitors() {
        let left = Rect {
            x: -1280,
            y: -200,
            width: 1280,
            height: 1024,
        };
        let p = place(
            Point { x: -5, y: -190 },
            (120, 40),
            Some(155),
            left,
            8,
            false,
        );
        assert!(p.window.x >= left.x && p.window.x + p.window.width <= 0);
        assert!(p.window.y >= left.y);
    }
}
