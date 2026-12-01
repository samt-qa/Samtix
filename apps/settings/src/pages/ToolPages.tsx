// The three tool pages. Setting keys match each module's `default_settings()`
// in `crates/modules/*`. Phase 3 and 4 extend these pages with the format
// list, custom formats and the rename engine options.

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useState } from "react";
import { Group, NumberInput, Row, Segmented, Select, Slider, SwitchRow } from "../components/Controls";
import { CustomFormatsGroup, effectiveFormats, FormatsGroup, OpenEditorRow } from "./ColorFormats";
import { ActivationGroup, HotkeyRow, ModulePage } from "./ModulePage";

const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
const bool = (v: unknown) => v === true;
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

export function ColorPickerPage(props: { onOpenEditor: () => void }) {
  const { l10n } = useLocalization();
  const clickId = useId();
  const formatId = useId();
  const historyId = useId();
  return (
    <ModulePage id="color_picker">
      {(ctx) => {
        const formatNames = effectiveFormats(ctx.settings)
          .filter((f) => f.enabled || f.name === ctx.settings.default_format)
          .map((f) => f.name);
        return (
          <>
            <ActivationGroup ctx={ctx} />
            <Group title={l10n.getString("cp-group-behavior")}>
              <Row label={l10n.getString("cp-click-action")} htmlFor={clickId}>
                <Select
                  id={clickId}
                  value={str(ctx.settings.click_action, "copy")}
                  options={[
                    { value: "copy", label: l10n.getString("cp-click-copy") },
                    { value: "editor", label: l10n.getString("cp-click-editor") },
                  ]}
                  onChange={(v) => ctx.update({ click_action: v })}
                />
              </Row>
              <Row label={l10n.getString("cp-default-format")} htmlFor={formatId}>
                <Select
                  id={formatId}
                  value={str(ctx.settings.default_format, "HEX")}
                  options={formatNames.map((n) => ({ value: n, label: n }))}
                  onChange={(v) => ctx.update({ default_format: v })}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("cp-show-name")}
                hint={l10n.getString("cp-show-name-hint")}
                checked={bool(ctx.settings.show_color_name)}
                onChange={(v) => ctx.update({ show_color_name: v })}
              />
            </Group>
            <Group title={l10n.getString("cp-group-editor")}>
              <Row
                label={l10n.getString("cp-history-length")}
                hint={l10n.getString("cp-history-hint")}
                htmlFor={historyId}
              >
                <NumberInput
                  id={historyId}
                  min={1}
                  max={100}
                  value={num(ctx.settings.history_length, 20)}
                  onChange={(v) => ctx.update({ history_length: v })}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("cp-show-contrast")}
                hint={l10n.getString("cp-show-contrast-hint")}
                checked={ctx.settings.show_contrast_checker !== false}
                onChange={(v) => ctx.update({ show_contrast_checker: v })}
              />
              <OpenEditorRow onOpen={props.onOpenEditor} />
            </Group>
            <FormatsGroup settings={ctx.settings} update={ctx.update} />
            <CustomFormatsGroup settings={ctx.settings} update={ctx.update} />
          </>
        );
      }}
    </ModulePage>
  );
}

type ColorMode = "theme" | "windows" | "custom";

export function AlwaysOnTopPage() {
  const { l10n } = useLocalization();
  const colorId = useId();
  const thickId = useId();
  const opacityId = useId();
  const exclId = useId();
  const ghostOpacityId = useId();
  return (
    <ModulePage id="always_on_top">
      {(ctx) => {
        const frameOff = !bool(ctx.settings.frame_enabled);
        const ghostOff = !bool(ctx.settings.ghost_enabled);
        const ghostOpacity = num(ctx.settings.ghost_opacity, 60);
        const mode = str(ctx.settings.frame_color_mode, "theme") as ColorMode;
        const thickness = num(ctx.settings.frame_thickness, 4);
        const opacity = num(ctx.settings.frame_opacity, 100);
        return (
          <>
            <ActivationGroup ctx={ctx} />
            <Group title={l10n.getString("aot-group-frame")}>
              <SwitchRow
                label={l10n.getString("aot-frame-enabled")}
                checked={!frameOff}
                onChange={(v) => ctx.update({ frame_enabled: v })}
              />
              <Row label={l10n.getString("aot-frame-color")} disabled={frameOff} stacked>
                <Segmented<ColorMode>
                  label={l10n.getString("aot-frame-color")}
                  value={mode}
                  disabled={frameOff}
                  options={[
                    { value: "theme", label: l10n.getString("aot-color-theme") },
                    { value: "windows", label: l10n.getString("aot-color-windows") },
                    { value: "custom", label: l10n.getString("aot-color-custom") },
                  ]}
                  onChange={(v) => ctx.update({ frame_color_mode: v })}
                />
              </Row>
              {mode === "custom" && (
                <Row label={l10n.getString("aot-custom-color")} htmlFor={colorId} disabled={frameOff}>
                  <span className="color-field" dir="ltr">
                    <input
                      id={colorId}
                      type="color"
                      value={str(ctx.settings.frame_color, "#8A1538")}
                      disabled={frameOff}
                      onChange={(e) => ctx.update({ frame_color: e.target.value.toUpperCase() })}
                    />
                    <code>{str(ctx.settings.frame_color, "#8A1538").toUpperCase()}</code>
                  </span>
                </Row>
              )}
              <Row label={l10n.getString("aot-frame-thickness")} htmlFor={thickId} disabled={frameOff}>
                <Slider
                  id={thickId}
                  min={1}
                  max={15}
                  value={thickness}
                  disabled={frameOff}
                  display={l10n.getString("unit-px", { value: thickness })}
                  onChange={(v) => ctx.update({ frame_thickness: v })}
                />
              </Row>
              <Row label={l10n.getString("aot-frame-opacity")} htmlFor={opacityId} disabled={frameOff}>
                <Slider
                  id={opacityId}
                  min={10}
                  max={100}
                  step={5}
                  value={opacity}
                  disabled={frameOff}
                  display={l10n.getString("unit-percent", { value: opacity })}
                  onChange={(v) => ctx.update({ frame_opacity: v })}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("aot-rounded")}
                checked={bool(ctx.settings.rounded_corners)}
                disabled={frameOff}
                onChange={(v) => ctx.update({ rounded_corners: v })}
              />
            </Group>
            <Group title={l10n.getString("aot-group-behavior")}>
              <SwitchRow
                label={l10n.getString("aot-sound")}
                checked={bool(ctx.settings.sound)}
                onChange={(v) => ctx.update({ sound: v })}
              />
              <SwitchRow
                label={l10n.getString("aot-game-mode")}
                checked={bool(ctx.settings.disable_in_game_mode)}
                onChange={(v) => ctx.update({ disable_in_game_mode: v })}
              />
            </Group>
            <Group title={l10n.getString("aot-group-ghost")}>
              <SwitchRow
                label={l10n.getString("aot-ghost-enabled")}
                hint={l10n.getString("aot-ghost-enabled-hint")}
                checked={!ghostOff}
                onChange={(v) => ctx.update({ ghost_enabled: v })}
              />
              <HotkeyRow ctx={ctx} field="ghost_hotkey" disabled={ghostOff} />
              <Row
                label={l10n.getString("aot-ghost-opacity")}
                hint={l10n.getString("aot-ghost-opacity-hint")}
                htmlFor={ghostOpacityId}
                disabled={ghostOff}
              >
                <Slider
                  id={ghostOpacityId}
                  min={20}
                  max={90}
                  step={5}
                  value={ghostOpacity}
                  disabled={ghostOff}
                  display={l10n.getString("unit-percent", { value: ghostOpacity })}
                  onChange={(v) => ctx.update({ ghost_opacity: v })}
                />
              </Row>
            </Group>
            <Group title={l10n.getString("aot-group-exclusions")}>
              <Row label={l10n.getString("aot-group-exclusions")} hint={l10n.getString("aot-exclusions-hint")} htmlFor={exclId} stacked>
                <ExclusionList
                  id={exclId}
                  value={Array.isArray(ctx.settings.excluded_apps) ? (ctx.settings.excluded_apps as string[]) : []}
                  onChange={(apps) => ctx.update({ excluded_apps: apps })}
                />
              </Row>
            </Group>
          </>
        );
      }}
    </ModulePage>
  );
}

/** One program name per line; saved as a trimmed, de-duplicated list. */
export function ExclusionList(props: {
  id: string;
  value: string[];
  onChange: (v: string[]) => void;
  placeholder?: string;
}) {
  const [text, setText] = useState(props.value.join("\n"));
  const joined = props.value.join("\n");
  // Follow outside changes (import, focus refresh) without fighting typing.
  useEffect(() => {
    setText((t) => (clean(t).join("\n") === joined ? t : joined));
  }, [joined]);
  return (
    <textarea
      id={props.id}
      className="textarea"
      dir="ltr"
      rows={4}
      spellCheck={false}
      value={text}
      placeholder={props.placeholder ?? "game.exe"}
      onChange={(e) => {
        setText(e.target.value);
        props.onChange(clean(e.target.value));
      }}
    />
  );
}

function clean(text: string): string[] {
  const seen = new Set<string>();
  return text
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter((l) => l && !seen.has(l.toLowerCase()) && seen.add(l.toLowerCase()));
}

/** Subfolder levels offered (0 = all), plus a deeper stored value. */
function levelOptions(current: number): number[] {
  const base = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];
  return base.includes(current) ? base : [...base, current];
}

export function RenamePage() {
  const { l10n } = useLocalization();
  const historyId = useId();
  const levelsId = useId();
  return (
    <ModulePage id="rename">
      {(ctx) => (
        <>
          <Group title={l10n.getString("rn-group-integration")}>
            <SwitchRow
              label={l10n.getString("rn-context-menu")}
              hint={l10n.getString("rn-context-menu-hint")}
              checked={bool(ctx.settings.context_menu)}
              onChange={(v) => ctx.update({ context_menu: v })}
            />
          </Group>
          <Group title={l10n.getString("rn-group-adding")}>
            <SwitchRow
              label={l10n.getString("rn-drag-drop")}
              hint={l10n.getString("rn-drag-drop-hint")}
              checked={ctx.settings.drag_drop !== false}
              onChange={(v) => ctx.update({ drag_drop: v })}
            />
            <SwitchRow
              label={l10n.getString("rn-paste")}
              hint={l10n.getString("rn-paste-hint")}
              checked={ctx.settings.paste !== false}
              onChange={(v) => ctx.update({ paste: v })}
            />
            <Row
              label={l10n.getString("rn-subfolder-levels")}
              hint={l10n.getString("rn-subfolder-levels-hint")}
              htmlFor={levelsId}
            >
              <Select
                id={levelsId}
                value={String(num(ctx.settings.subfolder_levels, 0))}
                options={levelOptions(num(ctx.settings.subfolder_levels, 0)).map((n) => ({
                  value: String(n),
                  label:
                    n === 0
                      ? l10n.getString("rn-levels-all")
                      : l10n.getString("rn-levels-count", { count: n }),
                }))}
                onChange={(v) => ctx.update({ subfolder_levels: Number(v) })}
              />
            </Row>
          </Group>
          <Group title={l10n.getString("rn-group-folders")}>
            <SwitchRow
              label={l10n.getString("rn-qf-enabled")}
              hint={l10n.getString("rn-qf-enabled-hint")}
              checked={ctx.settings.quick_folders !== false}
              onChange={(v) => ctx.update({ quick_folders: v })}
            />
            {[
              { key: "folders_context_menu", id: "rn-qf-context-menu", hint: "rn-qf-context-menu-hint" },
              { key: "folders_series", id: "rn-qf-series" },
              { key: "folders_templates", id: "rn-qf-templates", hint: "rn-qf-templates-hint" },
              { key: "folders_paste", id: "rn-qf-paste" },
              { key: "folders_copy_structure", id: "rn-qf-copy" },
              { key: "folders_open_after", id: "rn-qf-open-after" },
            ].map((s) => (
              <SwitchRow
                key={s.key}
                label={l10n.getString(s.id)}
                hint={s.hint ? l10n.getString(s.hint) : undefined}
                checked={ctx.settings[s.key] !== false}
                disabled={ctx.settings.quick_folders === false}
                onChange={(v) => ctx.update({ [s.key]: v })}
              />
            ))}
          </Group>
          <Group title={l10n.getString("rn-group-history")}>
            <SwitchRow
              label={l10n.getString("rn-remember-last")}
              checked={bool(ctx.settings.remember_last)}
              onChange={(v) => ctx.update({ remember_last: v })}
            />
            <Row label={l10n.getString("rn-max-history")} htmlFor={historyId}>
              <NumberInput
                id={historyId}
                min={0}
                max={100}
                value={num(ctx.settings.max_history, 20)}
                onChange={(v) => ctx.update({ max_history: v })}
              />
            </Row>
          </Group>
        </>
      )}
    </ModulePage>
  );
}
