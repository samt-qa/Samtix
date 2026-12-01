// Color Picker page parts added in Phase 3: format order and visibility,
// custom formats with a live preview, and the editor link. Keys match
// `crates/modules/color-picker/src/config.rs`; the effective list is built the
// same way (stored order, then missing built-ins, then new custom formats).
// Ported from PowerToys Settings `ColorPickerPage.xaml` (format list with
// reordering, "Add custom format" dialog with a template and preview).

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useState } from "react";
import { api, type Settings } from "../api";
import { Button, Group, Row, Switch } from "../components/Controls";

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
];

const SAMPLE_COLOR = "#8A1538";

export interface FormatEntry {
  name: string;
  enabled: boolean;
}

export interface CustomFormat {
  name: string;
  template: string;
}

export function customFormats(settings: Settings): CustomFormat[] {
  return Array.isArray(settings.custom_formats)
    ? (settings.custom_formats as CustomFormat[]).filter(
        (c) => typeof c?.name === "string" && typeof c?.template === "string",
      )
    : [];
}

/** Same rules as `Config::from_settings`. */
export function effectiveFormats(settings: Settings): FormatEntry[] {
  const custom = customFormats(settings).filter((c) => c.name.trim() && !BUILTIN_FORMATS.includes(c.name));
  const known = (n: string) => BUILTIN_FORMATS.includes(n) || custom.some((c) => c.name === n);
  const out: FormatEntry[] = [];
  const stored = Array.isArray(settings.formats) ? (settings.formats as Partial<FormatEntry>[]) : [];
  for (const f of stored) {
    if (typeof f?.name !== "string" || !known(f.name) || out.some((o) => o.name === f.name)) continue;
    out.push({ name: f.name, enabled: f.enabled !== false });
  }
  for (const n of BUILTIN_FORMATS) if (!out.some((o) => o.name === n)) out.push({ name: n, enabled: false });
  for (const c of custom) if (!out.some((o) => o.name === c.name)) out.push({ name: c.name, enabled: true });
  return out;
}

export function ArrowIcon(props: { up: boolean }) {
  return (
    <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} aria-hidden focusable={false}>
      <path d={props.up ? "M12 19V5M6 11l6-6 6 6" : "M12 5v14M6 13l6 6 6-6"} />
    </svg>
  );
}

export function OpenEditorRow(props: { onOpen: () => void }) {
  const { l10n } = useLocalization();
  return (
    <Row label={l10n.getString("cp-open-editor")} hint={l10n.getString("cp-open-editor-hint")}>
      <Button onClick={props.onOpen}>{l10n.getString("cp-open-editor")}</Button>
    </Row>
  );
}

export function FormatsGroup(props: { settings: Settings; update: (patch: Settings) => void }) {
  const { l10n } = useLocalization();
  const list = effectiveFormats(props.settings);
  const move = (i: number, by: number) => {
    const next = [...list];
    const [item] = next.splice(i, 1);
    if (!item) return;
    next.splice(i + by, 0, item);
    props.update({ formats: next });
  };
  const toggle = (i: number, enabled: boolean) =>
    props.update({ formats: list.map((f, j) => (j === i ? { ...f, enabled } : f)) });
  return (
    <Group title={l10n.getString("cp-group-formats")}>
      <div className="row">
        <span className="row-hint">{l10n.getString("cp-formats-hint")}</span>
      </div>
      {list.map((f, i) => (
        <div className="row cp-format-row" key={f.name}>
          <span className="row-label" dir="ltr">
            {f.name}
          </span>
          <div className="row-control">
            <button
              type="button"
              className="icon-btn"
              disabled={i === 0}
              aria-label={l10n.getString("cp-format-move-up", { name: f.name })}
              onClick={() => move(i, -1)}
            >
              <ArrowIcon up />
            </button>
            <button
              type="button"
              className="icon-btn"
              disabled={i === list.length - 1}
              aria-label={l10n.getString("cp-format-move-down", { name: f.name })}
              onClick={() => move(i, 1)}
            >
              <ArrowIcon up={false} />
            </button>
            <Switch
              label={l10n.getString("cp-format-toggle", { name: f.name })}
              checked={f.enabled}
              onChange={(v) => toggle(i, v)}
            />
          </div>
        </div>
      ))}
    </Group>
  );
}

export function CustomFormatsGroup(props: { settings: Settings; update: (patch: Settings) => void }) {
  const { l10n } = useLocalization();
  const custom = customFormats(props.settings);
  const formats = effectiveFormats(props.settings);

  const add = () => {
    let n = custom.length + 1;
    const taken = (name: string) => BUILTIN_FORMATS.includes(name) || custom.some((c) => c.name === name);
    while (taken(l10n.getString("cp-custom-new-name", { n }))) n += 1;
    const name = l10n.getString("cp-custom-new-name", { n });
    props.update({
      custom_formats: [...custom, { name, template: "rgb(%Re, %Gr, %Bl)" }],
      formats: [...formats, { name, enabled: true }],
    });
  };

  const change = (i: number, next: CustomFormat) => {
    const old = custom[i];
    if (!old) return;
    const patch: Settings = { custom_formats: custom.map((c, j) => (j === i ? next : c)) };
    if (old.name !== next.name) {
      patch.formats = formats.map((f) => (f.name === old.name ? { ...f, name: next.name } : f));
      if (props.settings.default_format === old.name) patch.default_format = next.name;
    }
    props.update(patch);
  };

  const remove = (i: number) => {
    const old = custom[i];
    if (!old) return;
    props.update({
      custom_formats: custom.filter((_, j) => j !== i),
      formats: formats.filter((f) => f.name !== old.name),
    });
  };

  return (
    <Group title={l10n.getString("cp-group-custom")}>
      <div className="row">
        <span className="row-hint">
          {l10n.getString("cp-custom-hint")}{" "}
          <code dir="ltr">rgb(%Re, %Gr, %Bl)</code>
        </span>
      </div>
      {custom.map((c, i) => (
        <CustomFormatRow
          key={i}
          format={c}
          duplicate={
            BUILTIN_FORMATS.includes(c.name) || custom.some((o, j) => j !== i && o.name === c.name) || !c.name.trim()
          }
          onChange={(next) => change(i, next)}
          onRemove={() => remove(i)}
        />
      ))}
      <div className="row">
        <Button onClick={add}>{l10n.getString("cp-custom-add")}</Button>
      </div>
    </Group>
  );
}

function CustomFormatRow(props: {
  format: CustomFormat;
  duplicate: boolean;
  onChange: (f: CustomFormat) => void;
  onRemove: () => void;
}) {
  const { l10n } = useLocalization();
  const nameId = useId();
  const templateId = useId();
  const [preview, setPreview] = useState("");
  useEffect(() => {
    let live = true;
    api
      .colorPreview(props.format.template, SAMPLE_COLOR)
      .then((p) => live && setPreview(p))
      .catch(() => live && setPreview(""));
    return () => {
      live = false;
    };
  }, [props.format.template]);
  return (
    <div className="row cp-custom-row" data-stacked="true">
      <div className="cp-custom-fields">
        <label className="cp-field">
          <span className="row-label">{l10n.getString("cp-custom-name")}</span>
          <input
            id={nameId}
            className="select cp-input"
            value={props.format.name}
            aria-invalid={props.duplicate}
            onChange={(e) => props.onChange({ ...props.format, name: e.target.value })}
          />
        </label>
        <label className="cp-field cp-field-wide">
          <span className="row-label">{l10n.getString("cp-custom-template")}</span>
          <input
            id={templateId}
            className="select cp-input"
            dir="ltr"
            spellCheck={false}
            value={props.format.template}
            onChange={(e) => props.onChange({ ...props.format, template: e.target.value })}
          />
        </label>
        <button
          type="button"
          className="icon-btn cp-remove"
          aria-label={l10n.getString("cp-custom-remove", { name: props.format.name })}
          onClick={props.onRemove}
        >
          <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} aria-hidden focusable={false}>
            <path d="M6 6l12 12M18 6L6 18" />
          </svg>
        </button>
      </div>
      {props.duplicate && (
        <span className="row-error" role="alert">
          {l10n.getString("cp-custom-name-taken")}
        </span>
      )}
      <span className="row-hint">
        {l10n.getString("cp-custom-preview")}{" "}
        <span className="cp-preview-swatch" style={{ background: SAMPLE_COLOR }} />{" "}
        <code dir="ltr">{preview}</code>
      </span>
    </div>
  );
}
