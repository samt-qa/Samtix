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

/** A window fading out on the start side, and the same window coming back
 *  in its old place, with the "reopen" arrow between them. */
function UndoCloseArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      {/* Desktop */}
      <rect x="8" y="8" width="204" height="114" rx="10" fill="var(--surface)" stroke="var(--border)" strokeWidth="1.5" />
      {/* Closed window: dashed outline */}
      <rect x="22" y="26" width="78" height="58" rx="6" fill="none" stroke="var(--text-muted)" strokeWidth="1.5" strokeDasharray="4 3" opacity="0.7" />
      <path d="M88 32l6 6m0-6-6 6" stroke="var(--text-muted)" strokeWidth="1.5" strokeLinecap="round" opacity="0.7" />
      {/* Reopened window */}
      <rect x="116" y="40" width="84" height="64" rx="6" {...frame} />
      <rect x="116" y="40" width="84" height="13" rx="6" fill="var(--primary)" />
      <rect x="126" y="62" width="44" height="5" rx="2.5" fill="var(--border)" />
      <rect x="126" y="72" width="60" height="5" rx="2.5" fill="var(--border)" />
      <rect x="126" y="82" width="34" height="5" rx="2.5" fill="var(--border)" />
      {/* Folder icon in the reopened window */}
      <path d="M170 82h18v12h-18z" fill="var(--accent)" opacity="0.9" />
      <path d="M170 82l3-3h6l2 3" fill="var(--accent)" />
      {/* Arrow: from the closed place to the new window */}
      <path d="M62 96c10 18 46 22 60 6" fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinecap="round" />
      <path d="M114 96l9 6-2-10" fill="none" stroke="var(--accent)" strokeWidth="2.5" strokeLinecap="round" strokeLinejoin="round" />
    </svg>
  );
}

/** A treemap of a drive with one large block highlighted. */
function DiskMapArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      <g stroke="var(--surface-2)" strokeWidth="2.5">
        <rect x="18" y="18" width="104" height="94" rx="4" fill="var(--primary)" />
        <rect x="122" y="18" width="80" height="52" rx="4" fill="var(--accent)" />
        <rect x="122" y="70" width="44" height="42" rx="4" fill="color-mix(in srgb, var(--primary) 55%, var(--surface-2))" />
        <rect x="166" y="70" width="36" height="22" rx="4" fill="color-mix(in srgb, var(--accent) 60%, var(--surface-2))" />
        <rect x="166" y="92" width="36" height="20" rx="4" fill="var(--border)" />
        <rect x="18" y="80" width="56" height="32" rx="4" fill="color-mix(in srgb, var(--primary) 75%, var(--surface-2))" />
      </g>
      <text x="30" y="40" direction="ltr" fontFamily="ui-monospace, Consolas, monospace" fontSize="11" fontWeight="700" fill="var(--on-primary)">
        48 GB
      </text>
      <text x="132" y="38" direction="ltr" fontFamily="ui-monospace, Consolas, monospace" fontSize="9" fontWeight="700" fill="var(--surface-2)">
        21 GB
      </text>
    </svg>
  );
}

/** A port badge connected to a process row, with a search field. */
function PortInspectorArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      {/* Search field with ":3000" */}
      <rect x="22" y="22" width="110" height="22" rx="11" fill="var(--surface)" stroke="var(--primary)" strokeWidth="1.5" />
      <circle cx="35" cy="33" r="5" fill="none" stroke="var(--primary)" strokeWidth="1.8" />
      <path d="m39 37 4 4" stroke="var(--primary)" strokeWidth="1.8" strokeLinecap="round" />
      <text x="50" y="37.5" direction="ltr" fontFamily="ui-monospace, Consolas, monospace" fontSize="11" fontWeight="700" fill="var(--text)">
        3000
      </text>
      {/* Rows */}
      {[56, 76, 96].map((y, i) => (
        <g key={y}>
          <rect
            x="22"
            y={y}
            width="176"
            height="16"
            rx="4"
            fill={i === 0 ? "var(--primary-soft)" : "var(--surface)"}
            stroke={i === 0 ? "var(--primary)" : "none"}
            strokeWidth="1.2"
          />
          <rect x="28" y={y + 5} width="22" height="6" rx="3" fill={i === 0 ? "var(--primary)" : "var(--border)"} />
          <rect x="58" y={y + 5} width={i === 0 ? 54 : 40} height="6" rx="3" fill="var(--text-muted)" opacity="0.55" />
          <circle cx="186" cy={y + 8} r="4" fill={i === 0 ? "var(--accent)" : "var(--border)"} />
        </g>
      ))}
      {/* Plug */}
      <g transform="translate(160 20)">
        <path d="M8 0v7M16 0v7" stroke="var(--accent)" strokeWidth="2.5" strokeLinecap="round" />
        <path d="M4 7h16v6a8 8 0 0 1-16 0z" fill="var(--accent)" />
      </g>
    </svg>
  );
}

/** A small floating timer card above a window, with a progress ring. */
function TimersArt() {
  const r = 26;
  const c = 2 * Math.PI * r;
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="22" width="150" height="96" rx="8" {...frame} />
      <rect x="10" y="22" width="150" height="15" rx="8" {...bar} />
      <rect x="24" y="52" width="70" height="6" rx="3" fill="var(--border)" />
      <rect x="24" y="66" width="96" height="6" rx="3" fill="var(--border)" />
      <rect x="24" y="80" width="56" height="6" rx="3" fill="var(--border)" />
      {/* Floating timer */}
      <rect x="112" y="10" width="98" height="84" rx="12" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="2" />
      <circle cx="161" cy="52" r={r} fill="none" stroke="var(--border)" strokeWidth="5" />
      <circle
        cx="161"
        cy="52"
        r={r}
        fill="none"
        stroke="var(--primary)"
        strokeWidth="5"
        strokeLinecap="round"
        strokeDasharray={`${c * 0.68} ${c}`}
        transform="rotate(-90 161 52)"
      />
      <text
        x="161"
        y="56"
        textAnchor="middle"
        direction="ltr"
        fontFamily="ui-monospace, Consolas, monospace"
        fontSize="12"
        fontWeight="700"
        fill="var(--text)"
      >
        17:05
      </text>
      <circle cx="198" cy="20" r="4" fill="var(--accent)" />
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
    case "undo_close":
      return <UndoCloseArt />;
    case "disk_map":
      return <DiskMapArt />;
    case "port_inspector":
      return <PortInspectorArt />;
    case "timers":
      return <TimersArt />;
  }
}
