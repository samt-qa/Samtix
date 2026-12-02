// Inline icons (stroke = currentColor) and the brand mark. Decorative: every
// use sits next to visible text, so they are hidden from assistive tech.

import type { ModuleId } from "../api";

type P = { size?: number };

const base = (size: number) => ({
  width: size,
  height: size,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
  focusable: false,
});

/** The app icon (`src-tauri/icons/icon.svg`) with flat colors; the tray uses its small variant. */
export function BrandMark({ size = 28 }: P) {
  return (
    <svg width={size} height={size} viewBox="0 0 1024 1024" aria-hidden focusable={false}>
      <rect x="32" y="32" width="960" height="960" rx="216" fill="#8A1538" />
      <g fill="none" strokeLinecap="round" strokeLinejoin="round">
        <path d="M352 816 L512 656 L672 816" stroke="#F4F4F5" strokeOpacity={0.5} strokeWidth={96} />
        <path d="M224 720 L512 432 L800 720" stroke="#F4F4F5" strokeWidth={128} />
      </g>
      <polygon points="512,136 600,224 512,312 424,224" fill="#D4B465" />
    </svg>
  );
}

export function GearIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="12" r="3" />
      <path d="M19.4 15a1.7 1.7 0 0 0 .3 1.8l.1.1a2 2 0 1 1-2.8 2.8l-.1-.1a1.7 1.7 0 0 0-1.8-.3 1.7 1.7 0 0 0-1 1.5V21a2 2 0 1 1-4 0v-.1a1.7 1.7 0 0 0-1.1-1.5 1.7 1.7 0 0 0-1.8.3l-.1.1a2 2 0 1 1-2.8-2.8l.1-.1a1.7 1.7 0 0 0 .3-1.8 1.7 1.7 0 0 0-1.5-1H3a2 2 0 1 1 0-4h.1a1.7 1.7 0 0 0 1.5-1.1 1.7 1.7 0 0 0-.3-1.8l-.1-.1a2 2 0 1 1 2.8-2.8l.1.1a1.7 1.7 0 0 0 1.8.3H9a1.7 1.7 0 0 0 1-1.5V3a2 2 0 1 1 4 0v.1a1.7 1.7 0 0 0 1 1.5 1.7 1.7 0 0 0 1.8-.3l.1-.1a2 2 0 1 1 2.8 2.8l-.1.1a1.7 1.7 0 0 0-.3 1.8V9a1.7 1.7 0 0 0 1.5 1H21a2 2 0 1 1 0 4h-.1a1.7 1.7 0 0 0-1.5 1z" />
    </svg>
  );
}

export function InfoIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="12" r="9" />
      <path d="M12 11v5M12 8h.01" />
    </svg>
  );
}

export function PipetteIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="m2 22 1-1h3l9-9" />
      <path d="M3 21v-3l9-9" />
      <path d="m15 6 3.4-3.4a2.1 2.1 0 1 1 3 3L18 9l.4.4a2.1 2.1 0 1 1-3 3l-3.8-3.8a2.1 2.1 0 1 1 3-3l.4.4Z" />
    </svg>
  );
}

export function PinIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M12 17v5" />
      <path d="M9 10.8a2 2 0 0 1-1.1 1.8l-1.8.9A2 2 0 0 0 5 15.2V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.8a2 2 0 0 0-1.1-1.8l-1.8-.9a2 2 0 0 1-1.1-1.7V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z" />
    </svg>
  );
}

export function RenameIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M4 7V5h10v2M9 5v12M7 17h4" />
      <path d="M16 13h5M18.5 10.5v9M16.5 19.5h4M16.5 10.5h4" />
    </svg>
  );
}

/** Keyboard with a swap arrow: text tools. */
export function TextToolsIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <rect x="2.5" y="11" width="19" height="10" rx="2" />
      <path d="M6 14.5h.01M9.5 14.5h.01M13 14.5h.01M16.5 14.5h.01M8 18h8" />
      <path d="M7 7.5h10M14.5 5 17 7.5 14.5 10" />
      <path d="M10 3H7.5" />
    </svg>
  );
}

/** A note with text lines and a spark: saved snippets. */
export function SnippetsIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M14 3H6a2 2 0 0 0-2 2v14a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V9z" />
      <path d="M14 3v6h6" />
      <path d="M8 13h8M8 17h5" />
    </svg>
  );
}

/** A camera inside crop corners: screenshots. */
export function CameraCropIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M3 8V5a2 2 0 0 1 2-2h3M16 3h3a2 2 0 0 1 2 2v3M21 16v3a2 2 0 0 1-2 2h-3M8 21H5a2 2 0 0 1-2-2v-3" />
      <rect x="7" y="8.5" width="10" height="8" rx="1.5" />
      <path d="M10 8.5l.8-1.5h2.4l.8 1.5" />
      <circle cx="12" cy="12.5" r="2" />
    </svg>
  );
}


export function ClipboardIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <rect x="6" y="4" width="12" height="17" rx="2" />
      <path d="M9 4a1 1 0 0 1 1-1h4a1 1 0 0 1 1 1v1.5H9z" />
      <path d="M9 11h6M9 15h4" />
    </svg>
  );
}

/** A window with a curved "back" arrow (Undo Close Window). */
export function UndoWindowIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <rect x="3" y="4" width="18" height="14" rx="2" />
      <path d="M3 8h18" />
      <path d="M8 11.5h6a2.5 2.5 0 0 1 0 5h-3" />
      <path d="m10 9.5-2 2 2 2" />
    </svg>
  );
}

/** Nested rectangles of a treemap (Disk space map). */
export function TreemapIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <rect x="3" y="3" width="18" height="18" rx="2" />
      <path d="M12 3v18M12 12h9M16.5 12v9M3 14h9" />
    </svg>
  );
}

/** A plug with a magnifier (Port Inspector). */
export function PortIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M7 3v4M11 3v4" />
      <path d="M5 7h8v3a4 4 0 0 1-8 0z" />
      <path d="M9 14v3a3 3 0 0 0 3 3h1" />
      <circle cx="17.5" cy="15.5" r="3" />
      <path d="m19.7 17.7 1.8 1.8" />
    </svg>
  );
}

/** A stopwatch (Timers). */
export function TimerIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <circle cx="12" cy="13.5" r="7.5" />
      <path d="M12 13.5V10M10 2.5h4M12 2.5V6M18.5 6.5 20 5" />
    </svg>
  );
}

/** Three linked blocks (Recipes). */
export function RecipeIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <rect x="3" y="3" width="8" height="6" rx="1.5" />
      <rect x="13" y="9" width="8" height="6" rx="1.5" />
      <rect x="3" y="15" width="8" height="6" rx="1.5" />
      <path d="M11 6h2.5a1.5 1.5 0 0 1 1.5 1.5V9M15 15v1.5a1.5 1.5 0 0 1-1.5 1.5H11" />
    </svg>
  );
}

/** An open tray with a file dropping in (Drop Shelf). */
export function ShelfIcon({ size = 20 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M3 13h4.5l1.5 3h6l1.5-3H21" />
      <path d="M3 13l2.5-5h13L21 13v6a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 19z" />
      <path d="M12 2.5v7M9 7l3 3 3-3" />
    </svg>
  );
}

export function ModuleIcon({ id, size }: { id: ModuleId; size?: number }) {
  switch (id) {
    case "color_picker":
      return <PipetteIcon size={size} />;
    case "always_on_top":
      return <PinIcon size={size} />;
    case "rename":
      return <RenameIcon size={size} />;
    case "text_tools":
      return <TextToolsIcon size={size} />;
    case "snippets":
      return <SnippetsIcon size={size} />;
    case "screenshot":
      return <CameraCropIcon size={size} />;
    case "clipboard":
      return <ClipboardIcon size={size} />;
    case "undo_close":
      return <UndoWindowIcon size={size} />;
    case "disk_map":
      return <TreemapIcon size={size} />;
    case "port_inspector":
      return <PortIcon size={size} />;
    case "timers":
      return <TimerIcon size={size} />;
    case "recipes":
      return <RecipeIcon size={size} />;
    case "drop_shelf":
      return <ShelfIcon size={size} />;
  }
}

export function ExternalIcon({ size = 14 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M14 4h6v6M20 4l-9 9M18 14v5a1 1 0 0 1-1 1H5a1 1 0 0 1-1-1V7a1 1 0 0 1 1-1h5" />
    </svg>
  );
}

export function WarningIcon({ size = 18 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M10.3 3.9 1.8 18a2 2 0 0 0 1.7 3h17a2 2 0 0 0 1.7-3L13.7 3.9a2 2 0 0 0-3.4 0z" />
      <path d="M12 9v4M12 17h.01" />
    </svg>
  );
}

export function ResetIcon({ size = 16 }: P) {
  return (
    <svg {...base(size)}>
      <path d="M3 12a9 9 0 1 0 3-6.7L3 8" />
      <path d="M3 3v5h5" />
    </svg>
  );
}
