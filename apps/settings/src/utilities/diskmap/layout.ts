// Chart geometry for the Disk space map: a squarified treemap (Bruls,
// Huizing & van Wijk, "Squarified Treemaps", 2000) and sunburst arcs.
// Pure functions; the sizes come from the Rust tree.

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

export interface Placed<T> {
  item: T;
  rect: Rect;
}

/** Worst aspect ratio of a row of areas laid along a side of length `side`. */
function worst(row: number[], side: number): number {
  const s = row.reduce((a, b) => a + b, 0);
  if (s <= 0 || side <= 0) return Infinity;
  const max = Math.max(...row);
  const min = Math.min(...row);
  const s2 = s * s;
  const w2 = side * side;
  return Math.max((w2 * max) / s2, s2 / (w2 * min));
}

/**
 * Lay out `items` (largest first works best) in `bounds`, each with an
 * area proportional to `value(item)`. Items with no size are left out.
 */
export function squarify<T>(items: T[], value: (t: T) => number, bounds: Rect): Placed<T>[] {
  const list = items.filter((t) => value(t) > 0);
  const total = list.reduce((s, t) => s + value(t), 0);
  if (total <= 0 || bounds.w <= 0 || bounds.h <= 0) return [];
  const scale = (bounds.w * bounds.h) / total;
  const areas = list.map((t) => value(t) * scale);
  const out: Placed<T>[] = [];
  let r = { ...bounds };
  let row: number[] = [];
  let start = 0;

  const flush = (end: number) => {
    const s = row.reduce((a, b) => a + b, 0);
    if (s <= 0) return;
    if (r.w >= r.h) {
      // A column on the start of the wider side.
      const w = Math.min(r.w, s / r.h);
      let y = r.y;
      for (let i = start; i < end; i++) {
        const h = areas[i] / w;
        out.push({ item: list[i], rect: { x: r.x, y, w, h } });
        y += h;
      }
      r = { x: r.x + w, y: r.y, w: r.w - w, h: r.h };
    } else {
      const h = Math.min(r.h, s / r.w);
      let x = r.x;
      for (let i = start; i < end; i++) {
        const w = areas[i] / h;
        out.push({ item: list[i], rect: { x, y: r.y, w, h } });
        x += w;
      }
      r = { x: r.x, y: r.y + h, w: r.w, h: r.h - h };
    }
  };

  for (let i = 0; i < areas.length; i++) {
    const side = Math.min(r.w, r.h);
    if (row.length === 0 || worst([...row, areas[i]], side) <= worst(row, side)) {
      row.push(areas[i]);
    } else {
      flush(i);
      start = i;
      row = [areas[i]];
    }
  }
  flush(areas.length);
  return out;
}

/** Mirror a rectangle inside `width` (right-to-left layouts). */
export function mirror(r: Rect, width: number): Rect {
  return { ...r, x: width - r.x - r.w };
}

/** Shrink a rectangle by `p` on every side (never below zero). */
export function inset(r: Rect, p: number): Rect {
  return { x: r.x + p, y: r.y + p, w: Math.max(0, r.w - 2 * p), h: Math.max(0, r.h - 2 * p) };
}

// ----- sunburst -------------------------------------------------------------------

export interface Arc<T> {
  item: T;
  depth: number;
  /** Angles in radians, clockwise from 12 o'clock. */
  start: number;
  end: number;
}

interface Tree<T> {
  children: T[];
}

/**
 * Rings for a sunburst: depth 1 is the inner ring. Each child gets a share
 * of its parent's angle proportional to `value`; arcs thinner than
 * `minAngle` are dropped (they would be invisible).
 */
export function sunburst<T extends Tree<T>>(
  root: T,
  value: (t: T) => number,
  depth: number,
  minAngle = 0.004,
): Arc<T>[] {
  const out: Arc<T>[] = [];
  const walk = (node: T, d: number, start: number, end: number) => {
    if (d > depth) return;
    const total = value(node);
    if (total <= 0) return;
    let a = start;
    for (const c of node.children) {
      const span = ((end - start) * value(c)) / total;
      if (span >= minAngle) {
        out.push({ item: c, depth: d, start: a, end: a + span });
        walk(c, d + 1, a, a + span);
      }
      a += span;
    }
  };
  walk(root, 1, 0, Math.PI * 2);
  return out;
}

/** SVG path of a ring segment centred on (cx, cy). */
export function arcPath(cx: number, cy: number, r0: number, r1: number, a0: number, a1: number): string {
  const full = a1 - a0 >= Math.PI * 2 - 1e-6;
  const pt = (r: number, a: number) => [cx + r * Math.sin(a), cy - r * Math.cos(a)] as const;
  if (full) {
    // Two half rings: an arc cannot start and end at the same point.
    const mid = a0 + Math.PI;
    return `${arcPath(cx, cy, r0, r1, a0, mid)} ${arcPath(cx, cy, r0, r1, mid, a1)}`;
  }
  const large = a1 - a0 > Math.PI ? 1 : 0;
  const [x0, y0] = pt(r1, a0);
  const [x1, y1] = pt(r1, a1);
  const [x2, y2] = pt(r0, a1);
  const [x3, y3] = pt(r0, a0);
  return [
    `M${x0.toFixed(2)} ${y0.toFixed(2)}`,
    `A${r1} ${r1} 0 ${large} 1 ${x1.toFixed(2)} ${y1.toFixed(2)}`,
    `L${x2.toFixed(2)} ${y2.toFixed(2)}`,
    r0 > 0 ? `A${r0} ${r0} 0 ${large} 0 ${x3.toFixed(2)} ${y3.toFixed(2)}` : "",
    "Z",
  ].join(" ");
}

// ----- colours ----------------------------------------------------------------------

/** Distinct hues that sit well next to the Samtix maroon and gold. */
export const PALETTE = ["#8A1538", "#B8963E", "#2E7D6B", "#3B6FB6", "#9C6FB4", "#C9748A", "#5F7D95", "#7A8B3A"];

/** Stable colour for a file extension. */
export function extColor(ext: string): string {
  let h = 0;
  for (const ch of ext) h = (h * 31 + ch.charCodeAt(0)) >>> 0;
  return PALETTE[h % PALETTE.length];
}
