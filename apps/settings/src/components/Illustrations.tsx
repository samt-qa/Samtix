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

const mono = "ui-monospace, Consolas, monospace";

/** Wrong-layout text becomes Arabic; a small actions menu beside it. */
function TextToolsArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      <rect x="10" y="10" width="200" height="16" rx="10" {...bar} />
      <circle cx="22" cy="18" r="2.5" fill="var(--surface-2)" />
      <circle cx="30" cy="18" r="2.5" fill="var(--surface-2)" />

      {/* Before: typed with the wrong layout (struck through) */}
      <rect x="20" y="36" width="70" height="20" rx="4" fill="var(--surface)" stroke="var(--border)" />
      <text x="55" y="50" direction="ltr" textAnchor="middle" fontFamily={mono} fontSize="11" fill="var(--text-muted)">
        dukd hgpdk
      </text>
      <path d="M26 46h58" stroke="var(--error)" strokeWidth="1.2" opacity="0.7" />

      {/* Arrow */}
      <path d="M55 60v10m-4-4 4 4 4-4" stroke="var(--primary)" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" />

      {/* After: fixed text, selected */}
      <rect x="20" y="74" width="70" height="22" rx="4" fill="var(--primary)" opacity="0.15" />
      <rect x="20" y="74" width="70" height="22" rx="4" fill="none" stroke="var(--primary)" strokeWidth="1.4" />
      <text x="55" y="89" direction="rtl" textAnchor="middle" fontSize="12" fontWeight="600" fill="var(--text)">
        يعني الحين
      </text>

      {/* Actions menu */}
      <rect x="108" y="34" width="92" height="76" rx="6" fill="var(--surface)" stroke="var(--border)" strokeWidth="1.2" />
      <rect x="112" y="38" width="84" height="16" rx="3" fill="var(--primary-soft)" />
      <text x="118" y="50" direction="ltr" fontFamily={mono} fontSize="9.5" fontWeight="600" fill="var(--text)">
        Aa → AA
      </text>
      <rect x="118" y="62" width="58" height="5" rx="2.5" fill="var(--border)" />
      <path d="M112 74h84" stroke="var(--border)" strokeWidth="1" />
      <rect x="118" y="81" width="46" height="5" rx="2.5" fill="var(--border)" />
      <text x="118" y="103" direction="ltr" fontFamily={mono} fontSize="9.5" fill="var(--accent)">
        {"{ }"}
      </text>
      <rect x="136" y="97" width="40" height="5" rx="2.5" fill="var(--border)" />
    </svg>
  );
}

/** A picker menu of saved texts, one being inserted at the caret. */
function SnippetsArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      <rect x="10" y="10" width="200" height="16" rx="10" {...bar} />
      <circle cx="22" cy="18" r="2.5" fill="var(--surface-2)" />
      <circle cx="30" cy="18" r="2.5" fill="var(--surface-2)" />

      {/* Document with the inserted text */}
      <rect x="22" y="38" width="80" height="6" rx="3" fill="var(--border)" />
      <rect x="22" y="52" width="64" height="6" rx="3" fill="var(--border)" />
      <rect x="22" y="66" width="52" height="6" rx="3" fill="var(--primary)" opacity="0.85" />
      <rect x="22" y="80" width="70" height="6" rx="3" fill="var(--primary)" opacity="0.85" />
      <path d="M95 77v12" stroke="var(--text)" strokeWidth="1.6" strokeLinecap="round" />

      {/* Picker menu */}
      <rect x="116" y="36" width="84" height="74" rx="6" fill="var(--surface)" stroke="var(--border)" strokeWidth="1.2" />
      {[0, 1, 2].map((i) => (
        <g key={i}>
          {i === 1 && <rect x="120" y={40 + i * 22} width="76" height="20" rx="3" fill="var(--primary-soft)" />}
          <text x="126" y={54 + i * 22} direction="ltr" fontFamily={mono} fontSize="9.5" fontWeight="600" fill="var(--accent)">
            {i + 1}
          </text>
          <rect x="138" y={47 + i * 22} width={[46, 38, 52][i]} height="5" rx="2.5" fill={i === 1 ? "var(--primary)" : "var(--border)"} />
        </g>
      ))}
      <path d="M116 80 L100 84" stroke="var(--border)" strokeWidth="1" strokeDasharray="2 2" />
    </svg>
  );
}

function ScreenshotArt() {
  // A desktop frozen under a dim layer; the dragged area stays bright, with
  // its size badge, and the capture lands in a folder as an image file.
  const sel = { x: 46, y: 30, w: 92, h: 52 };
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <defs>
        <g id="ss-desktop">
          <rect x="10" y="10" width="200" height="110" rx="10" fill="var(--surface)" />
          <rect x="22" y="20" width="84" height="58" rx="5" {...frame} />
          <rect x="22" y="20" width="84" height="10" rx="5" {...bar} />
          <rect x="30" y="38" width="44" height="5" rx="2.5" fill="var(--text-muted)" opacity="0.55" />
          <rect x="30" y="48" width="62" height="5" rx="2.5" fill="var(--text-muted)" opacity="0.4" />
          <rect x="30" y="58" width="36" height="5" rx="2.5" fill="var(--text-muted)" opacity="0.4" />
          <rect x="88" y="44" width="70" height="56" rx="5" {...frame} />
          <rect x="88" y="44" width="70" height="10" rx="5" {...bar} />
          <circle cx="110" cy="74" r="10" fill="var(--accent)" opacity="0.85" />
          <path d="M96 94 L112 80 L122 88 L134 76 L150 94 Z" fill="var(--primary)" opacity="0.75" />
        </g>
        <clipPath id="ss-screen">
          <rect x="10" y="10" width="200" height="110" rx="10" />
        </clipPath>
        <clipPath id="ss-sel">
          <rect x={sel.x} y={sel.y} width={sel.w} height={sel.h} />
        </clipPath>
      </defs>
      <use href="#ss-desktop" />
      <rect x="10" y="10" width="200" height="110" rx="10" fill="#000" opacity="0.42" clipPath="url(#ss-screen)" />
      <use href="#ss-desktop" clipPath="url(#ss-sel)" />
      <rect x={sel.x} y={sel.y} width={sel.w} height={sel.h} fill="none" stroke="var(--primary)" strokeWidth="2" />
      <rect x="10" y="10" width="200" height="110" rx="10" fill="none" stroke="var(--border)" strokeWidth="2" />

      {/* Size badge */}
      <rect x={sel.x} y={sel.y + sel.h + 5} width="50" height="13" rx="4" fill="#1E1E22" />
      <text
        x={sel.x + 25}
        y={sel.y + sel.h + 14.5}
        direction="ltr"
        textAnchor="middle"
        fontFamily="ui-monospace, Consolas, monospace"
        fontSize="7.5"
        fontWeight="600"
        fill="#FFFFFF"
      >
        920 × 520
      </text>

      {/* Crosshair at the dragged corner */}
      <g stroke="#FFFFFF" strokeWidth="1.6" strokeLinecap="round">
        <path d={`M${sel.x + sel.w} ${sel.y + sel.h - 7}v14M${sel.x + sel.w - 7} ${sel.y + sel.h}h14`} />
      </g>

      {/* Folder receiving the image file */}
      <g>
        <path d="M160 74h14l4 5h22a4 4 0 0 1 4 4v22a4 4 0 0 1-4 4h-40a4 4 0 0 1-4-4V78a4 4 0 0 1 4-4z" fill="var(--accent)" />
        <rect x="170" y="62" width="22" height="28" rx="3" fill="var(--surface-2)" stroke="var(--border)" strokeWidth="1.5" />
        <rect x="174" y="67" width="14" height="10" rx="1.5" fill="var(--primary)" opacity="0.8" />
        <text
          x="181"
          y="86"
          direction="ltr"
          textAnchor="middle"
          fontFamily="ui-monospace, Consolas, monospace"
          fontSize="6"
          fontWeight="700"
          fill="var(--text)"
        >
          PNG
        </text>
        <path d="M156 86h28a4 4 0 0 1 4 4v15a4 4 0 0 1-4 4h-28a4 4 0 0 1-4-4V90a4 4 0 0 1 4-4z" transform="translate(8 0)" fill="var(--accent)" opacity="0.92" />
        <path d={`M${sel.x + sel.w + 4} ${sel.y + 14} C 168 40, 176 46, 180 58`} fill="none" stroke="var(--primary)" strokeWidth="1.6" strokeDasharray="3 3" />
        <path d="M176.5 55.5 L180 59 L183 55" fill="none" stroke="var(--primary)" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" />
      </g>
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

/** A chain of step blocks: picked color → HSL → pasted, on one shortcut. */
function RecipesArt() {
  const arrow = { stroke: "var(--primary)", strokeWidth: 2.5, fill: "none", strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      {/* Step 1: picked color */}
      <rect x="8" y="34" width="56" height="50" rx="10" {...frame} />
      <circle cx="36" cy="54" r="11" fill="#E07A5F" stroke="var(--surface)" strokeWidth="3" />
      <rect x="22" y="70" width="28" height="5" rx="2.5" fill="var(--border)" />
      {/* Step 2: format */}
      <rect x="82" y="34" width="56" height="50" rx="10" {...frame} />
      <text x="110" y="58" textAnchor="middle" direction="ltr" fontFamily="ui-monospace, Consolas, monospace" fontSize="11" fontWeight="700" fill="var(--text)">
        HSL
      </text>
      <rect x="96" y="66" width="28" height="5" rx="2.5" fill="var(--border)" />
      {/* Step 3: pasted into a document */}
      <rect x="156" y="34" width="56" height="50" rx="10" {...frame} />
      <rect x="168" y="46" width="32" height="5" rx="2.5" fill="var(--border)" />
      <rect x="168" y="56" width="22" height="5" rx="2.5" fill="var(--primary)" />
      <rect x="168" y="66" width="28" height="5" rx="2.5" fill="var(--border)" />
      <path d="M66 59h12M74 55l4 4-4 4" {...arrow} />
      <path d="M140 59h12M148 55l4 4-4 4" {...arrow} />
      {/* One shortcut runs it all */}
      <rect x="78" y="98" width="64" height="22" rx="6" fill="var(--surface-2)" stroke="var(--accent)" strokeWidth="2" />
      <text x="110" y="113" textAnchor="middle" direction="ltr" fontFamily="ui-monospace, Consolas, monospace" fontSize="10" fontWeight="700" fill="var(--text)">
        Ctrl+Alt+H
      </text>
      <path d="M110 98v-8" stroke="var(--accent)" strokeWidth="2" strokeDasharray="2 3" />
      <circle cx="36" cy="22" r="3" fill="var(--accent)" />
      <circle cx="110" cy="22" r="3" fill="var(--accent)" />
      <circle cx="184" cy="22" r="3" fill="var(--accent)" />
    </svg>
  );
}

/** A details window with a chip, and the performance bar floating above it. */
function SystemInfoArt() {
  const line = (x: number, y: number, w: number, fill = "var(--border)") => (
    <rect x={x} y={y} width={w} height="5" rx="2.5" fill={fill} />
  );
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="22" y="34" width="176" height="88" rx="8" {...frame} />
      <rect x="22" y="34" width="176" height="13" rx="8" {...bar} />
      {/* Chip */}
      <rect x="40" y="62" width="40" height="40" rx="5" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="2.5" />
      <rect x="51" y="73" width="18" height="18" rx="2" fill="var(--primary)" />
      {[48, 60, 72].map((x) => (
        <path key={`t${x}`} d={`M${x} 56v6M${x} 102v6`} stroke="var(--primary)" strokeWidth="2.5" strokeLinecap="round" />
      ))}
      {/* Details */}
      {line(96, 64, 80, "var(--accent)")}
      {line(96, 76, 64)}
      {line(96, 88, 84)}
      {line(96, 100, 52)}
      {/* Performance bar */}
      <rect x="54" y="6" width="112" height="22" rx="7" fill="var(--text)" opacity="0.88" />
      <path d="M62 19l4-6 3 4 3-5" stroke="var(--accent)" strokeWidth="2" fill="none" strokeLinecap="round" strokeLinejoin="round" />
      <rect x="78" y="13" width="18" height="4" rx="2" fill="var(--surface-2)" />
      <rect x="104" y="12" width="9" height="7" rx="1.5" stroke="var(--accent)" strokeWidth="1.6" fill="none" />
      <rect x="118" y="13" width="16" height="4" rx="2" fill="var(--surface-2)" />
      <rect x="141" y="13" width="18" height="4" rx="2" fill="var(--surface-2)" />
    </svg>
  );
}

/** Two folder windows, files parked on a small floating shelf between them. */
function DropShelfArt() {
  const arrow = { stroke: "var(--primary)", strokeWidth: 2.5, fill: "none", strokeLinecap: "round" as const, strokeLinejoin: "round" as const };
  const file = (x: number, y: number, fill: string) => (
    <g>
      <path d={`M${x} ${y}h11l5 5v15h-16z`} fill="var(--surface-2)" stroke="var(--border)" strokeWidth="1.5" strokeLinejoin="round" />
      <rect x={x + 3} y={y + 10} width="10" height="3" rx="1.5" fill={fill} />
    </g>
  );
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      {/* Source folder */}
      <rect x="6" y="30" width="62" height="82" rx="8" {...frame} />
      <rect x="6" y="30" width="62" height="13" rx="8" {...bar} />
      {file(16, 54, "var(--border)")}
      {file(40, 54, "var(--border)")}
      {/* Target folder */}
      <rect x="152" y="30" width="62" height="82" rx="8" {...frame} />
      <rect x="152" y="30" width="62" height="13" rx="8" {...bar} />
      <rect x="164" y="56" width="38" height="5" rx="2.5" fill="var(--border)" />
      <rect x="164" y="68" width="28" height="5" rx="2.5" fill="var(--border)" />
      {/* The shelf */}
      <rect x="80" y="12" width="60" height="70" rx="10" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="2" />
      <circle cx="132" cy="14" r="7" fill="var(--primary)" />
      <text x="132" y="17.5" textAnchor="middle" fontSize="9" fontWeight="700" fill="#fff">
        2
      </text>
      {file(88, 30, "var(--primary)")}
      {file(112, 30, "var(--accent)")}
      <rect x="90" y="62" width="40" height="5" rx="2.5" fill="var(--border)" />
      {/* Shake, then drop in; drag out later */}
      <path d="M40 96c6-6 10 6 16 0s10 6 16 0" {...arrow} stroke="var(--accent)" />
      <path d="M70 48l8-4M74 41l4 3-3 4" {...arrow} />
      <path d="M142 48l8 4M146 56l4-4-4-3" {...arrow} />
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
    case "text_tools":
      return <TextToolsArt />;
    case "snippets":
      return <SnippetsArt />;
    case "screenshot":
      return <ScreenshotArt />;
    case "clipboard":
      return <ClipboardArt />;
    case "undo_close":
      return <UndoCloseArt />;
    case "disk_map":
      return <DiskMapArt />;
    case "port_inspector":
      return <PortInspectorArt />;
    case "timers":
      return <TimersArt />;
    case "recipes":
      return <RecipesArt />;
    case "drop_shelf":
      return <DropShelfArt />;
    case "system_info":
      return <SystemInfoArt />;
  }
}
