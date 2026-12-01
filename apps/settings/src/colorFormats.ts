// Built-in Color Picker formats, in their default order. Same names as
// `BUILTIN` in `crates/color-core/src/format.rs`; the first three are on by
// default. Kept apart from the page so `api.ts` (mock defaults) can use it
// without a circular import.

export const BUILTIN_FORMATS = [
  "HEX",
  "RGB",
  "HSL",
  "HSV",
  "HSB",
  "HSI",
  "HWB",
  "CMYK",
  "CIELAB",
  "CIEXYZ",
  "Oklab",
  "Oklch",
  "NCol",
  "Decimal",
  "VEC4",
  "BGR",
  "HEX Int",
  "CSS oklch",
  "Tailwind",
  "Tailwind exact",
  "SwiftUI",
  "Flutter / Compose",
];
