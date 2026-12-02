//! Where everything goes, in physical pixels. Sizes are the old web bar's
//! CSS pixels scaled by the DPI; text is measured by the caller.

use super::ItemView;
use crate::Rect;

/// The bar's fonts.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Font {
    /// The reading (semibold).
    Value,
    /// The caption under it.
    Label,
    /// "Choose readings in Settings".
    Body,
}

impl Font {
    /// Em size in DIPs.
    pub fn size(self) -> i32 {
        match self {
            Font::Value => 14,
            Font::Label => 11,
            Font::Body => 13,
        }
    }
}

/// Lengths in DIPs (CSS pixels of the web version).
mod dip {
    pub const MARGIN: f32 = 2.0;
    pub const BORDER: f32 = 1.0;
    pub const PAD_X: f32 = 14.0;
    pub const PAD_Y: f32 = 6.0;
    pub const RADIUS: f32 = 12.0;
    pub const GAP: f32 = 4.0;
    pub const ITEM_PAD_X: f32 = 10.0;
    pub const ITEM_PAD_Y: f32 = 2.0;
    pub const ICON: f32 = 22.0;
    pub const ICON_GAP: f32 = 8.0;
    pub const EMPTY_PAD_X: f32 = 8.0;
    pub const EMPTY_PAD_Y: f32 = 4.0;
    pub const CLOSE: f32 = 20.0;
}

pub fn px(v: f32, dpi: u32) -> i32 {
    (v * dpi as f32 / 96.0).round() as i32
}

/// One reading on screen.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct ItemBox {
    /// The whole cell (tooltip area).
    pub cell: Rect,
    pub icon: Rect,
    pub value: Rect,
    pub label: Option<Rect>,
    /// Line before the item (not before the first one).
    pub separator: Option<Rect>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct Layout {
    pub dpi: u32,
    pub rtl: bool,
    /// Window size.
    pub width: i32,
    pub height: i32,
    /// The pill.
    pub bar: Rect,
    pub radius: f32,
    pub border: f32,
    pub items: Vec<ItemBox>,
    /// The "nothing to show" text.
    pub empty: Option<Rect>,
    /// Bounding square of the round close button (top inline-end corner).
    pub close: Rect,
}

impl Layout {
    /// Whether (x, y) (window pixels) is on the close button.
    pub fn on_close(&self, x: i32, y: i32) -> bool {
        let r = self.close.width as f32 / 2.0;
        let cx = self.close.x as f32 + r;
        let cy = self.close.y as f32 + r;
        let (dx, dy) = (x as f32 + 0.5 - cx, y as f32 + 0.5 - cy);
        dx * dx + dy * dy <= r * r
    }

    pub fn size(&self) -> (i32, i32) {
        (self.width, self.height)
    }
}

/// Place `views` for `dpi`. `measure(font, text)` returns the text's
/// width and line height in pixels. In RTL the readings run right to left,
/// icons sit to the right of their text and the close button moves left.
pub fn layout(
    views: &[ItemView],
    labels: bool,
    empty_text: &str,
    rtl: bool,
    dpi: u32,
    measure: &mut dyn FnMut(Font, &str) -> (i32, i32),
) -> Layout {
    let p = |v: f32| px(v, dpi);
    let margin = p(dip::MARGIN);
    let border = p(dip::BORDER).max(1);
    let (pad_x, pad_y) = (p(dip::PAD_X), p(dip::PAD_Y));
    let (ipx, ipy) = (p(dip::ITEM_PAD_X), p(dip::ITEM_PAD_Y));
    let icon = p(dip::ICON);
    let icon_gap = p(dip::ICON_GAP);
    let gap = p(dip::GAP);
    let sep_w = p(1.0).max(1);

    let value_h = measure(Font::Value, "0%").1;
    let label_h = if labels {
        let base = measure(Font::Label, "Ag").1;
        views
            .iter()
            .map(|v| measure(Font::Label, &v.label).1)
            .fold(base, i32::max)
    } else {
        0
    };
    let col_h = value_h + label_h;

    // Cell widths in logical order: the text column is as wide as the
    // widest of the value, the caption and the room they reserve.
    let widths: Vec<i32> = views
        .iter()
        .map(|v| {
            let value = measure(Font::Value, &v.value)
                .0
                .max(measure(Font::Value, &v.value_room).0);
            let label = if labels && !v.label.is_empty() {
                measure(Font::Label, &v.label)
                    .0
                    .max(measure(Font::Label, &v.label_room).0)
            } else {
                0
            };
            2 * ipx + icon + icon_gap + value.max(label)
        })
        .collect();

    let mut items = Vec::with_capacity(views.len());
    let (content_w, content_h, empty) = if views.is_empty() {
        let (w, h) = measure(Font::Body, empty_text);
        let (epx, epy) = (p(dip::EMPTY_PAD_X), p(dip::EMPTY_PAD_Y));
        (w + 2 * epx, h + 2 * epy, Some((w, h, epx, epy)))
    } else {
        let item_h = icon.max(col_h) + 2 * ipy;
        let total = widths.iter().sum::<i32>() + gap * (widths.len() as i32 - 1);
        (total, item_h, None)
    };

    let bar = Rect {
        x: margin,
        y: margin,
        width: 2 * (border + pad_x) + content_w,
        height: 2 * (border + pad_y) + content_h,
    };
    let content_x = bar.x + border + pad_x;
    let content_y = bar.y + border + pad_y;

    let empty = empty.map(|(w, h, epx, epy)| Rect {
        x: content_x + epx,
        y: content_y + epy,
        width: w,
        height: h,
    });

    if !views.is_empty() {
        // Logical start offsets, then mirrored for RTL.
        let mut x_logical = Vec::with_capacity(views.len());
        let mut off = 0;
        for w in &widths {
            x_logical.push(off);
            off += w + gap;
        }
        for (i, (&w, &lx)) in widths.iter().zip(&x_logical).enumerate() {
            let x = if rtl {
                content_x + content_w - lx - w
            } else {
                content_x + lx
            };
            let cell = Rect {
                x,
                y: content_y,
                width: w,
                height: content_h,
            };
            let text_w = w - 2 * ipx - icon - icon_gap;
            let icon_x = if rtl { x + w - ipx - icon } else { x + ipx };
            let text_x = if rtl {
                icon_x - icon_gap - text_w
            } else {
                icon_x + icon + icon_gap
            };
            let icon_r = Rect {
                x: icon_x,
                y: content_y + (content_h - icon) / 2,
                width: icon,
                height: icon,
            };
            let col_y = content_y + (content_h - col_h) / 2;
            let value = Rect {
                x: text_x,
                y: col_y,
                width: text_w,
                height: value_h,
            };
            let label = (labels && !views[i].label.is_empty()).then_some(Rect {
                x: text_x,
                y: col_y + value_h,
                width: text_w,
                height: label_h,
            });
            let separator = (i > 0).then_some(Rect {
                x: if rtl { x + w - sep_w } else { x },
                y: content_y,
                width: sep_w,
                height: content_h,
            });
            items.push(ItemBox {
                cell,
                icon: icon_r,
                value,
                label,
                separator,
            });
        }
    }

    let d = p(dip::CLOSE);
    let close = Rect {
        x: if rtl { bar.x } else { bar.x + bar.width - d },
        y: bar.y,
        width: d,
        height: d,
    };
    Layout {
        dpi,
        rtl,
        width: bar.width + 2 * margin,
        height: bar.height + 2 * margin,
        bar,
        radius: dip::RADIUS * dpi as f32 / 96.0,
        border: (dip::BORDER * dpi as f32 / 96.0).max(1.0),
        items,
        empty,
        close,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::perf_bar::{Level, Metric};

    fn view(m: Metric, value: &str, label: &str) -> ItemView {
        ItemView {
            metric: m,
            value: value.into(),
            label: label.into(),
            tip: String::new(),
            level: Level::Low,
            value_room: "100%".into(),
            label_room: String::new(),
        }
    }

    /// 7 px per character; line heights 18 (value) / 14 / 16.
    fn fake(font: Font, text: &str) -> (i32, i32) {
        let h = match font {
            Font::Value => 18,
            Font::Label => 14,
            Font::Body => 16,
        };
        (text.chars().count() as i32 * 7, h)
    }

    #[test]
    fn ltr_items_run_left_to_right() {
        let v = [
            view(Metric::Cpu, "5%", "CPU"),
            view(Metric::Memory, "40%", "Memory"),
        ];
        let l = layout(&v, true, "", false, 96, &mut fake);
        // Text column: max("100%" = 28, "Memory" = 42).
        assert_eq!(l.items[1].value.width, 42);
        assert_eq!(l.items[0].value.width, 28);
        // 2 margin + 1 border + 14 padding.
        assert_eq!(l.items[0].cell.x, 17);
        assert!(l.items[0].icon.x < l.items[0].value.x);
        assert!(l.items[0].cell.x < l.items[1].cell.x);
        assert_eq!(l.items[0].separator, None);
        assert_eq!(l.items[1].separator.map(|s| s.x), Some(l.items[1].cell.x));
        // Height: 18 + 14 = 32 text, + 2·2 item padding, + 2·(6+1), + 2·2.
        assert_eq!(l.height, 32 + 4 + 14 + 4);
        assert_eq!(l.width, l.bar.width + 4);
        let last = l.items[1].cell;
        assert_eq!(last.x + last.width, l.bar.x + l.bar.width - 15);
        // Close button in the top-right corner.
        assert_eq!(l.close.x + l.close.width, l.bar.x + l.bar.width);
        assert!(l.on_close(l.close.x + 10, l.close.y + 10));
        assert!(!l.on_close(l.close.x, l.close.y));
    }

    #[test]
    fn rtl_mirrors_the_order() {
        let v = [
            view(Metric::Cpu, "5%", "CPU"),
            view(Metric::Memory, "40%", "Memory"),
        ];
        let ltr = layout(&v, true, "", false, 96, &mut fake);
        let rtl = layout(&v, true, "", true, 96, &mut fake);
        assert_eq!((ltr.width, ltr.height), (rtl.width, rtl.height));
        assert!(
            rtl.items[0].cell.x > rtl.items[1].cell.x,
            "first reading on the right"
        );
        assert!(
            rtl.items[0].icon.x > rtl.items[0].value.x,
            "icon right of text"
        );
        let first = rtl.items[0].cell;
        assert_eq!(first.x + first.width, rtl.bar.x + rtl.bar.width - 15);
        let sep = rtl.items[1].separator.expect("separator");
        assert_eq!(sep.x, rtl.items[1].cell.x + rtl.items[1].cell.width - 1);
        assert_eq!(rtl.close.x, rtl.bar.x);
    }

    #[test]
    fn labels_off_and_empty() {
        let v = [view(Metric::Cpu, "5%", "")];
        let l = layout(&v, false, "", false, 96, &mut fake);
        // Icon (22) is taller than the value line (18).
        assert_eq!(l.height, 22 + 4 + 14 + 4);
        assert_eq!(l.items[0].label, None);
        let e = layout(&[], true, "Choose", false, 96, &mut fake);
        assert!(e.items.is_empty());
        let r = e.empty.expect("empty text");
        assert_eq!((r.width, r.height), (42, 16));
        assert_eq!(e.bar.width, 2 * 15 + 42 + 16);
    }

    #[test]
    fn scales_with_dpi() {
        let v = [view(Metric::Cpu, "5%", "CPU")];
        let a = layout(&v, true, "", false, 96, &mut fake);
        let b = layout(&v, true, "", false, 192, &mut fake);
        assert_eq!(b.items[0].icon.width, 2 * a.items[0].icon.width);
        assert_eq!(b.close.width, 40);
        assert!((b.radius - 24.0).abs() < 1e-3);
        assert!(b.width > a.width);
    }
}
