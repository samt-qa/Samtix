// Small explanatory drawings for each tool page, drawn with the theme
// variables so they follow light/dark. Purely decorative.

import type { ModuleId } from "../api";

const frame = { fill: "var(--surface-2)", stroke: "var(--border)", strokeWidth: 2 };
const bar = { fill: "var(--border)" };

function ColorPickerArt() {
  return (
    <svg viewBox="0 0 220 130" aria-hidden focusable={false}>
      <rect x="10" y="10" width="200" height="110" rx="10" {...frame} />
      <rect x="10" y="10" width="200" height="18" rx="10" {...bar} />
      <rect x="28" y="44" width="54" height="54" rx="8" fill="#2E7D6B" />
      <rect x="92" y="44" width="54" height="54" rx="8" fill="#E0A93B" />
      <rect x="156" y="44" width="36" height="54" rx="8" fill="#3B6FB6" />
      <circle cx="118" cy="71" r="22" fill="var(--surface-2)" stroke="var(--primary)" strokeWidth="3" />
      <g stroke="var(--border)" strokeWidth="1">
        <path d="M104 71h28M118 57v28M111 57v28M125 57v28M104 64h28M104 78h28" />
      </g>
      <rect x="113" y="66" width="10" height="10" fill="#E0A93B" stroke="var(--primary)" strokeWidth="2" />
      <rect x="136" y="94" width="66" height="22" rx="6" fill="var(--surface-2)" stroke="var(--border)" strokeWidth="1.5" />
      <rect x="142" y="100" width="10" height="10" rx="2" fill="#E0A93B" />
      <rect x="158" y="102" width="38" height="6" rx="3" fill="var(--text-muted)" />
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

export function Illustration({ id }: { id: ModuleId }) {
  switch (id) {
    case "color_picker":
      return <ColorPickerArt />;
    case "always_on_top":
      return <AlwaysOnTopArt />;
    case "rename":
      return <RenameArt />;
  }
}
