// WCAG 2.x contrast checker for the color editor: text color on a
// background, the ratio, AA/AAA badges for normal and large text and a live
// sample. Each side follows the selected color or holds a fixed color; by
// default the selected color is checked as text on white. The ratio is
// computed in Rust (`samtix_color_core::contrast` through `colorContrast`).
// Switched off with `show_contrast_checker` on the Color Picker page.

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useState } from "react";
import { api, type ContrastInfo } from "../api";
import { Group } from "../components/Controls";

/** One side: the selected color, or a fixed `#RRGGBB`. */
type Side = { follow: true } | { follow: false; hex: string };

const WHITE = "#FFFFFF";
const BLACK = "#000000";

function normalize(text: string): string | null {
  const t = text.trim().replace(/^#/, "");
  if (/^[0-9a-f]{6}$/i.test(t)) return `#${t.toUpperCase()}`;
  if (/^[0-9a-f]{3}$/i.test(t))
    return `#${[...t].map((c) => c + c).join("").toUpperCase()}`;
  return null;
}

function SwapIcon() {
  return (
    <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} strokeLinecap="round" strokeLinejoin="round" aria-hidden focusable={false}>
      <path d="M4 7h16M4 7l4-4M4 7l4 4M20 17H4M20 17l-4-4M20 17l-4 4" />
    </svg>
  );
}

export function ContrastChecker(props: { current: string }) {
  const { l10n } = useLocalization();
  const [fg, setFg] = useState<Side>({ follow: true });
  const [bg, setBg] = useState<Side>({ follow: false, hex: WHITE });
  const [result, setResult] = useState<ContrastInfo | null>(null);
  const fgHex = fg.follow ? props.current : fg.hex;
  const bgHex = bg.follow ? props.current : bg.hex;

  useEffect(() => {
    let live = true;
    api
      .colorContrast(fgHex, bgHex)
      .then((r) => live && setResult(r))
      .catch(() => live && setResult(null));
    return () => {
      live = false;
    };
  }, [fgHex, bgHex]);

  const criteria: { id: string; pass: boolean | undefined }[] = [
    { id: "cp-contrast-aa-normal", pass: result?.aa_normal },
    { id: "cp-contrast-aa-large", pass: result?.aa_large },
    { id: "cp-contrast-aaa-normal", pass: result?.aaa_normal },
    { id: "cp-contrast-aaa-large", pass: result?.aaa_large },
  ];

  return (
    <Group title={l10n.getString("cp-contrast")}>
      <div className="cp-contrast">
        <div className="cp-contrast-sides">
          <SidePicker
            label={l10n.getString("cp-contrast-text")}
            side={fg}
            hex={fgHex}
            current={props.current}
            onChange={setFg}
          />
          <button
            type="button"
            className="icon-btn cp-contrast-swap"
            aria-label={l10n.getString("cp-contrast-swap")}
            title={l10n.getString("cp-contrast-swap")}
            onClick={() => {
              setFg(bg);
              setBg(fg);
            }}
          >
            <SwapIcon />
          </button>
          <SidePicker
            label={l10n.getString("cp-contrast-background")}
            side={bg}
            hex={bgHex}
            current={props.current}
            onChange={setBg}
          />
        </div>

        <div className="cp-contrast-result">
          <div className="cp-contrast-sample" style={{ background: bgHex, color: fgHex }}>
            <span className="cp-contrast-sample-large">{l10n.getString("cp-contrast-sample-large")}</span>
            <span>{l10n.getString("cp-contrast-sample-normal")}</span>
          </div>
          <div className="cp-contrast-score">
            <span className="row-hint">{l10n.getString("cp-contrast-ratio")}</span>
            <strong className="cp-contrast-ratio" dir="ltr">
              {result ? `${result.display}:1` : "–"}
            </strong>
            <ul className="cp-contrast-badges">
              {criteria.map((c) => (
                <li key={c.id} className="cp-contrast-badge" data-pass={c.pass === true}>
                  <span>{l10n.getString(c.id)}</span>
                  <strong>{l10n.getString(c.pass ? "cp-contrast-pass" : "cp-contrast-fail")}</strong>
                </li>
              ))}
            </ul>
          </div>
        </div>
        <span className="row-hint">{l10n.getString("cp-contrast-hint")}</span>
      </div>
    </Group>
  );
}

function SidePicker(props: {
  label: string;
  side: Side;
  hex: string;
  current: string;
  onChange: (s: Side) => void;
}) {
  const { l10n } = useLocalization();
  const id = useId();
  const [draft, setDraft] = useState(props.hex);
  // Follow outside changes (selected color, swap, presets).
  useEffect(() => setDraft(props.hex), [props.hex]);
  const invalid = normalize(draft) === null;
  const presets: { key: string; label: string; side: Side; hex: string }[] = [
    { key: "current", label: l10n.getString("cp-contrast-selected"), side: { follow: true }, hex: props.current },
    { key: "white", label: l10n.getString("cp-contrast-white"), side: { follow: false, hex: WHITE }, hex: WHITE },
    { key: "black", label: l10n.getString("cp-contrast-black"), side: { follow: false, hex: BLACK }, hex: BLACK },
  ];
  const active = (p: (typeof presets)[number]) =>
    p.side.follow ? props.side.follow : !props.side.follow && props.side.hex === p.hex;
  return (
    <div className="cp-contrast-side">
      <label className="row-label" htmlFor={id}>
        {props.label}
      </label>
      <span className="color-field" dir="ltr">
        <input
          type="color"
          value={props.hex.toLowerCase()}
          aria-label={props.label}
          onChange={(e) => props.onChange({ follow: false, hex: e.target.value.toUpperCase() })}
        />
        <input
          id={id}
          className="select cp-input cp-contrast-hex"
          spellCheck={false}
          value={draft}
          aria-invalid={invalid}
          onChange={(e) => {
            setDraft(e.target.value);
            // Apply full #RRGGBB while typing; the short #RGB form on blur.
            const hex = normalize(e.target.value);
            if (hex && e.target.value.replace(/^\s*#/, "").trim().length === 6)
              props.onChange({ follow: false, hex });
          }}
          onBlur={() => {
            const hex = normalize(draft);
            if (hex && hex !== props.hex) props.onChange({ follow: false, hex });
            else setDraft(props.hex);
          }}
        />
      </span>
      <div className="cp-contrast-presets" role="group" aria-label={props.label}>
        {presets.map((p) => (
          <button
            key={p.key}
            type="button"
            className="cp-contrast-preset"
            aria-pressed={active(p)}
            onClick={() => props.onChange(p.side)}
          >
            <span className="cp-preview-swatch" style={{ background: p.hex }} />
            {p.label}
          </button>
        ))}
      </div>
    </div>
  );
}
