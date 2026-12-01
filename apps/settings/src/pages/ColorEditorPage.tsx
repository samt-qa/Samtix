// Color Picker editor: history (pin, delete), every enabled format with a
// copy button, lighter and darker shades, manual RGB/HSL adjustment and the
// WCAG contrast checker (its own switch, `show_contrast_checker`).
// Opened by the runner after a pick (`--page color_picker_editor`) or from
// the Color Picker page. Every conversion is done in Rust (`colorInfo`).
// Follows PowerToys `ColorPickerUI/Views/ColorEditorView.xaml`.

import { useLocalization } from "@fluent/react";
import { useCallback, useEffect, useId, useRef, useState } from "react";
import { api, type ColorInfo, type HistoryAction, type HistoryEntry } from "../api";
import { Button, Group, Kbd, Row, Slider } from "../components/Controls";
import { PinIcon } from "../components/Icons";
import { normalizeLang } from "../i18n";
import { ContrastChecker } from "./ContrastChecker";
import { useStore } from "../store";

const icon = {
  width: 16,
  height: 16,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.8,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
  focusable: false,
};

function CopyIcon() {
  return (
    <svg {...icon}>
      <rect x="9" y="9" width="11" height="11" rx="2" />
      <path d="M5 15V6a2 2 0 0 1 2-2h9" />
    </svg>
  );
}

function TrashIcon() {
  return (
    <svg {...icon}>
      <path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a2 2 0 0 0 2 2h6a2 2 0 0 0 2-2l1-12M9 7V4h6v3" />
    </svg>
  );
}

function hex2(v: number) {
  return Math.max(0, Math.min(255, Math.round(v))).toString(16).padStart(2, "0").toUpperCase();
}

export function ColorEditorPage(props: { onBack: () => void }) {
  const { l10n } = useLocalization();
  const { state, toast } = useStore();
  const lang = normalizeLang(state.general.language);
  const picker = state.modules.find((m) => m.id === "color_picker");
  const hotkey = String(picker?.settings.hotkey ?? "Win+Shift+C");
  const showContrast = picker?.settings.show_contrast_checker !== false;

  const [history, setHistory] = useState<HistoryEntry[] | null>(null);
  const [current, setCurrent] = useState<string | null>(null);
  const [info, setInfo] = useState<ColorInfo | null>(null);
  const [hsl, setHsl] = useState<[number, number, number]>([0, 0, 0]);
  const hslEdit = useRef(false);

  const fail = useCallback(
    (e: unknown) => toast("error", l10n.getString("action-failed", { error: String(e) })),
    [toast, l10n],
  );

  /** Re-read the history; `newest` selects the latest pick. */
  const reload = useCallback(
    (newest: boolean) =>
      api
        .colorHistory()
        .then((h) => {
          setHistory(h);
          setCurrent((c) => (newest || !c ? (h[0]?.color ?? c) : c));
        })
        .catch(fail),
    [fail],
  );

  useEffect(() => {
    reload(true);
    const onFocus = () => reload(false);
    window.addEventListener("focus", onFocus);
    let off: (() => void) | undefined;
    api
      .onNavigate((p) => {
        if (p === "color_picker_editor") reload(true);
      })
      .then((f) => {
        off = f;
      })
      .catch(() => {});
    return () => {
      window.removeEventListener("focus", onFocus);
      off?.();
    };
  }, [reload]);

  useEffect(() => {
    if (!current) return;
    let live = true;
    api
      .colorInfo(current, lang)
      .then((i) => {
        if (!live) return;
        setInfo(i);
        if (!hslEdit.current) setHsl(i.hsl);
        hslEdit.current = false;
      })
      .catch(fail);
    return () => {
      live = false;
    };
  }, [current, lang, fail]);

  const edit = (action: HistoryAction, color?: string) =>
    api
      .colorHistoryEdit(action, color)
      .then((h) => {
        setHistory(h);
        if (action === "delete" && color === current) setCurrent(h[0]?.color ?? null);
      })
      .catch(fail);

  const copy = (value: string) =>
    api
      .copyText(value)
      .then(() => toast("info", l10n.getString("cp-copied", { value })))
      .catch(fail);

  const setRgb = (i: number, v: number) => {
    if (!info) return;
    const rgb = [...info.rgb];
    rgb[i] = v;
    setCurrent(`#${rgb.map(hex2).join("")}`);
  };

  const setHslPart = (i: number, v: number) => {
    const next: [number, number, number] = [...hsl];
    next[i] = v;
    setHsl(next);
    hslEdit.current = true;
    api.colorFromHsl(next[0], next[1], next[2]).then(setCurrent).catch(fail);
  };

  const entry = history?.find((e) => e.color === current);
  const sorted = history ? [...history.filter((e) => e.pinned), ...history.filter((e) => !e.pinned)] : [];

  return (
    <div className="page">
      <header className="page-header cp-editor-header">
        <div>
          <h1 className="page-title">{l10n.getString("cp-editor-title")}</h1>
          <p className="page-desc">{l10n.getString("cp-editor-desc")}</p>
        </div>
        <button type="button" className="link" onClick={props.onBack}>
          {l10n.getString("cp-editor-back")}
        </button>
      </header>

      <Group title={l10n.getString("cp-history")}>
        {history && history.length === 0 && !current ? (
          <div className="row">
            <span className="row-hint">
              {l10n.getString("cp-history-empty-before")} <Kbd keys={hotkey.split("+")} />{" "}
              {l10n.getString("cp-history-empty-after")}
            </span>
          </div>
        ) : (
          <div className="cp-history">
            <div className="cp-swatches" role="list">
              {sorted.map((e) => (
                <div role="listitem" key={e.color}>
                  <button
                    type="button"
                    className="cp-swatch"
                    style={{ background: e.color }}
                    data-pinned={e.pinned}
                    aria-pressed={e.color === current}
                    aria-label={l10n.getString("cp-history-select", { color: e.color })}
                    title={e.color}
                    onClick={() => setCurrent(e.color)}
                  />
                </div>
              ))}
            </div>
            <div className="cp-history-actions">
              {entry && (
                <>
                  <Button onClick={() => edit(entry.pinned ? "unpin" : "pin", entry.color)}>
                    <PinIcon size={16} />
                    {l10n.getString(entry.pinned ? "cp-history-unpin" : "cp-history-pin")}
                  </Button>
                  <Button onClick={() => edit("delete", entry.color)}>
                    <TrashIcon />
                    {l10n.getString("cp-history-delete")}
                  </Button>
                </>
              )}
              <Button onClick={() => edit("clear")} disabled={!history?.some((e) => !e.pinned)}>
                {l10n.getString("cp-history-clear")}
              </Button>
            </div>
          </div>
        )}
      </Group>

      {info && (
        <>
          <Group title={l10n.getString("cp-selected")}>
            <div className="cp-current">
              <div
                className="cp-current-swatch"
                style={{ background: info.hex, color: info.dark_text ? "#1a1a1a" : "#ffffff" }}
              >
                <bdi dir="ltr">{info.hex}</bdi>
              </div>
              <div className="cp-current-text">
                <strong className="cp-current-name">{l10n.getString(info.name_id)}</strong>
                <span className="row-hint">{l10n.getString("cp-name-hint")}</span>
                {!entry && (
                  <Button variant="primary" onClick={() => edit("add", info.hex)}>
                    {l10n.getString("cp-adjust-save")}
                  </Button>
                )}
              </div>
            </div>
            <Shades info={info} onPick={setCurrent} />
          </Group>

          <Group title={l10n.getString("cp-formats-values")}>
            {info.formats.map((f) => (
              <Row key={f.name} label={f.name}>
                <code className="cp-value" dir="ltr">
                  {f.value}
                </code>
                <button
                  type="button"
                  className="icon-btn"
                  aria-label={l10n.getString("cp-copy-value", { name: f.name })}
                  title={l10n.getString("cp-copy")}
                  onClick={() => copy(f.value)}
                >
                  <CopyIcon />
                </button>
              </Row>
            ))}
          </Group>

          <Group title={l10n.getString("cp-adjust")}>
            <AdjustRow label="cp-adjust-red" max={255} value={info.rgb[0]} onChange={(v) => setRgb(0, v)} />
            <AdjustRow label="cp-adjust-green" max={255} value={info.rgb[1]} onChange={(v) => setRgb(1, v)} />
            <AdjustRow label="cp-adjust-blue" max={255} value={info.rgb[2]} onChange={(v) => setRgb(2, v)} />
            <AdjustRow label="cp-adjust-hue" max={360} value={hsl[0]} unit="unit-degrees" onChange={(v) => setHslPart(0, v)} />
            <AdjustRow label="cp-adjust-saturation" max={100} value={hsl[1]} unit="unit-percent" onChange={(v) => setHslPart(1, v)} />
            <AdjustRow label="cp-adjust-lightness" max={100} value={hsl[2]} unit="unit-percent" onChange={(v) => setHslPart(2, v)} />
          </Group>

          {showContrast && <ContrastChecker current={info.hex} />}
        </>
      )}
    </div>
  );
}

function AdjustRow(props: { label: string; max: number; value: number; unit?: string; onChange: (v: number) => void }) {
  const { l10n } = useLocalization();
  const id = useId();
  return (
    <Row label={l10n.getString(props.label)} htmlFor={id}>
      <Slider
        id={id}
        min={0}
        max={props.max}
        value={props.value}
        display={props.unit ? l10n.getString(props.unit, { value: props.value }) : String(props.value)}
        onChange={props.onChange}
      />
    </Row>
  );
}

function Shades(props: { info: ColorInfo; onPick: (c: string) => void }) {
  const { l10n } = useLocalization();
  // Lightest → base → darkest, laid out along the reading direction.
  const row = [...[...props.info.lighter].reverse(), props.info.hex, ...props.info.darker];
  return (
    <div className="row" data-stacked="true">
      <div className="row-text">
        <span className="row-label">{l10n.getString("cp-shades")}</span>
        <span className="row-hint">{l10n.getString("cp-shades-hint")}</span>
      </div>
      <div className="cp-shades">
        {row.map((c, i) => (
          <button
            key={`${c}-${i}`}
            type="button"
            className="cp-shade"
            style={{ background: c }}
            aria-current={c === props.info.hex ? "true" : undefined}
            aria-label={l10n.getString("cp-history-select", { color: c })}
            title={c}
            onClick={() => props.onPick(c)}
          />
        ))}
      </div>
    </div>
  );
}
