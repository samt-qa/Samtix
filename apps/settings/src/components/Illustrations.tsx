// Small explanatory drawings for each tool page, drawn with the theme
// variables so they follow light/dark. Purely decorative.

import type { ModuleId } from "../api";

const frame = { fill: "var(--surface-2)", stroke: "var(--border)", strokeWidth: 2 };
const bar = { fill: "var(--border)" };

/** Mix two #RRGGBB colours (t = 0 → a, 1 → b). */
function mix(a: string, b: string, t: number): string {
  const p = (h: string, i: number) => parseInt(h.slice(1 + i * 2, 3 + i * 2), 16);
  const c = [0, 1, 2].map((i) => Math.round(p(a, i) + (p(b, i) - p(a, i)) * t));
  return `#${c.map((v) => v.toString(16).padStart(2, "0")).join("")}`;
}

// The loupe shows a 7×7 zoom of the sunset; the centre pixel is the pick.
const PICKED = "#E07A5F";
const LOUPE_ROWS = ["#9C6FB4", "#B571A0", "#C9748A", PICKED, "#E8925A", "#EEA957", "#F2C14E"];

function ColorPickerArt() {
  // Loupe: centre (88, 70), 7 cells of 8 px.
  const cx = 88;
  const cy = 70;
  const cell = 8;
  const origin = { x: cx - 3.5 * cell, y: cy - 3.5 * cell };
  const pixels = LOUPE_ROWS.flatMap((row, r) =>
    Array.from({ length: 7 }, (_, c) => {
      const fill = c < 3 ? mix(row, "#FFFFFF", (3 - c) * 0.07) : mix(row, "#000000", (c - 3) * 0.06);
      return (
        <rect
          key={`${r}-${c}`}
          x={origin.x + c * cell}
          y={origin.y + r * cell}
          width={cell}
          height={cell}
          fill={fill}
        />
      );
    }),
  );
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <defs>
        <linearGradient id="cp-sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#3B6FB6" />
          <stop offset="0.45" stopColor="#9C6FB4" />
          <stop offset="0.75" stopColor={PICKED} />
          <stop offset="1" stopColor="#F2C14E" />
        </linearGradient>
        <linearGradient id="cp-hill" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#2E7D6B" />
          <stop offset="1" stopColor="#1C5246" />
        </linearGradient>
        <clipPath id="cp-photo">
          <rect x="18" y="32" width="184" height="80" rx="6" />
        </clipPath>
        <clipPath id="cp-loupe">
          <circle cx={cx} cy={cy} r="27" />
        </clipPath>
      </defs>

      {/* Window with a photo */}
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      <rect x="10" y="10" width="200" height="16" rx="10" {...bar} />
      <circle cx="22" cy="18" r="2.5" fill="var(--surface-2)" />
      <circle cx="30" cy="18" r="2.5" fill="var(--surface-2)" />
      <g clipPath="url(#cp-photo)">
        <rect x="18" y="32" width="184" height="80" fill="url(#cp-sky)" />
        <circle cx="186" cy="90" r="11" fill="#F7D774" opacity="0.95" />
        <path d="M18 92 Q60 72 100 88 T202 82 V112 H18 Z" fill="url(#cp-hill)" opacity="0.85" />
        <path d="M18 102 Q70 88 120 100 T202 96 V112 H18 Z" fill="#1C5246" />
      </g>

      {/* Loupe: zoomed pixels, centre pixel outlined */}
      <circle cx={cx + 1.5} cy={cy + 2.5} r="30" fill="#000" opacity="0.18" />
      <g clipPath="url(#cp-loupe)">
        {pixels}
        <path
          d={Array.from({ length: 8 }, (_, i) => {
            const v = origin.x + i * cell;
            const h = origin.y + i * cell;
            return `M${v} ${origin.y}V${origin.y + 7 * cell}M${origin.x} ${h}H${origin.x + 7 * cell}`;
          }).join("")}
          stroke="#FFFFFF"
          strokeOpacity="0.25"
          strokeWidth="0.6"
        />
      </g>
      <rect x={cx - cell / 2} y={cy - cell / 2} width={cell} height={cell} fill="none" stroke="#FFFFFF" strokeWidth="1.6" />
      <rect x={cx - cell / 2 - 1.6} y={cy - cell / 2 - 1.6} width={cell + 3.2} height={cell + 3.2} fill="none" stroke="#1A1A1A" strokeWidth="0.8" />
      <circle cx={cx} cy={cy} r="28.5" fill="none" stroke="var(--surface-2)" strokeWidth="3.5" />
      <circle cx={cx} cy={cy} r="30.5" fill="none" stroke="var(--primary)" strokeWidth="1.5" />

      {/* Picked colour chip */}
      <g>
        <rect x="124" y="40" width="76" height="26" rx="13" fill="var(--surface-2)" stroke="var(--border)" strokeWidth="1.2" />
        <circle cx="137" cy="53" r="8" fill={PICKED} stroke="var(--border)" strokeWidth="1" />
        <text
          x="150"
          y="57"
          direction="ltr"
          textAnchor="start"
          fontFamily="ui-monospace, Consolas, monospace"
          fontSize="10.5"
          fontWeight="600"
          fill="var(--text)"
        >
          {PICKED}
        </text>
        <path d={`M124 53 L${cx + 31} ${cy - 6}`} stroke="var(--border)" strokeWidth="1" strokeDasharray="2 2" />
      </g>

      {/* Recent colours */}
      <g>
        {["#3B6FB6", "#2E7D6B", "#F2C14E", "var(--primary)"].map((c, i) => (
          <circle key={c} cx={140 + i * 14} cy="76" r="4.5" fill={c} stroke="var(--surface-2)" strokeWidth="1.5" />
        ))}
      </g>
    </svg>
  );
}

function AlwaysOnTopArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="14" y="14" width="120" height="86" rx="8" {...frame} />
      <rect x="14" y="14" width="120" height="16" rx="8" {...bar} />
      <rect x="150" y="36" width="56" height="70" rx="8" {...frame} />
      <rect x="150" y="36" width="56" height="14" rx="8" {...bar} />
      <rect x="66" y="40" width="112" height="80" rx="8" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="3.5" />
      <rect x="68" y="42" width="108" height="14" rx="6" fill="var(--surface)" />
      <rect x="80" y="68" width="60" height="6" rx="3" fill="var(--border)" />
      <rect x="80" y="80" width="80" height="6" rx="3" fill="var(--border)" />
      <rect x="80" y="92" width="44" height="6" rx="3" fill="var(--border)" />
      <circle cx="176" cy="40" r="11" fill="var(--accent)" />
      <path d="M176 35v6m-3 0h6m-3 0v5" stroke="var(--surface-2)" strokeWidth="2" strokeLinecap="round" />
    </svg>
  );
}

function RenameArt() {
  const row = (y: number, w1: number) => (
    <g key={y}>
      <rect x="20" y={y} width="12" height="14" rx="2" fill="var(--accent)" opacity="0.8" />
      <rect x="38" y={y + 4} width={w1} height="6" rx="3" fill="var(--text-muted)" opacity="0.6" />
      <path
        d={`M108 ${y + 7}h14m-4-4 4 4-4 4`}
        stroke="var(--primary)"
        strokeWidth="2"
        fill="none"
        strokeLinecap="round"
        strokeLinejoin="round"
      />
      <rect x="132" y={y} width="12" height="14" rx="2" fill="var(--accent)" />
      <rect x="150" y={y + 4} width="40" height="6" rx="3" fill="var(--primary)" opacity="0.85" />
    </g>
  );
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      {row(24, 60)}
      {row(48, 52)}
      {row(72, 64)}
      {row(96, 46)}
    </svg>
  );
}

function ClipboardArt() {
  // A clipboard on the start side, the searchable history list beside it.
  const item = (y: number, w: number, on: boolean, pin = false) => (
    <g key={y}>
      <rect
        x="92"
        y={y}
        width="108"
        height="20"
        rx="5"
        fill={on ? "var(--primary)" : "var(--surface-2)"}
        opacity={on ? 0.14 : 1}
        stroke={on ? "none" : "var(--border)"}
      />
      {on && <rect x="92" y={y + 5} width="3" height="10" rx="1.5" fill="var(--primary)" />}
      <rect x="101" y={y + 7} width={w} height="6" rx="3" fill={on ? "var(--primary)" : "var(--text-muted)"} opacity={on ? 0.9 : 0.55} />
      {pin && <circle cx="190" cy={y + 10} r="3.5" fill="var(--accent)" />}
    </g>
  );
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="20" y="22" width="56" height="88" rx="8" {...frame} />
      <rect x="36" y="16" width="24" height="12" rx="4" fill="var(--accent)" />
      <rect x="30" y="42" width="36" height="5" rx="2.5" {...bar} />
      <rect x="30" y="54" width="28" height="5" rx="2.5" {...bar} />
      <rect x="30" y="66" width="32" height="5" rx="2.5" {...bar} />
      <rect x="30" y="86" width="22" height="14" rx="3" fill="var(--primary)" opacity="0.85" />
      <rect x="88" y="14" width="116" height="104" rx="9" {...frame} />
      <rect x="96" y="22" width="100" height="14" rx="4" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="1.5" />
      <circle cx="104" cy="29" r="3" fill="none" stroke="var(--text-muted)" strokeWidth="1.5" />
      {item(42, 62, true)}
      {item(66, 48, false, true)}
      {item(90, 70, false)}
    </svg>
  );
}

export function Illustration({ id }: { id: ModuleId }) {
  switch (id) {
    case "color_picker":
      return <ColorPickerArt />;
    case "always_on_top":
      return <AlwaysOnTopArt />;
    case "rename":
      return <RenameArt />;
    case "clipboard":
      return <ClipboardArt />;
  }
}
