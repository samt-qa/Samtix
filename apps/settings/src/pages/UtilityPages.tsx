// Settings pages of Undo Close Window, Disk Space Map, Port Inspector and
// Timers. Setting keys match each module's `default_settings()` in
// `crates/modules/undo-close` and `crates/modules/utilities`.

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useState } from "react";
import { Group, NumberInput, Row, Segmented, Select, SwitchRow } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { ActivationGroup, ModulePage, type ModuleCtx } from "./ModulePage";
import { ExclusionList } from "./ToolPages";

const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
const on = (v: unknown, fallback = true) => (typeof v === "boolean" ? v : fallback);
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

/** "Show in the tray menu", shared by the four tools. */
function TrayRow(props: { ctx: ModuleCtx; prefix: "uc" | "dm" | "pi" | "tm"; settingKey?: string }) {
  const { l10n } = useLocalization();
  const { ctx, prefix } = props;
  const settingKey = props.settingKey ?? "tray_entry";
  return (
    <SwitchRow
      label={l10n.getString(`${prefix}-tray-entry`)}
      hint={l10n.getString(`${prefix}-tray-hint`)}
      checked={on(ctx.settings[settingKey])}
      onChange={(v) => ctx.update({ [settingKey]: v })}
    />
  );
}

// ---------------------------------------------------------------------------

export function UndoClosePage() {
  const { l10n } = useLocalization();
  const maxId = useId();
  const listLabelId = useId();
  const listHintId = useId();
  const exclId = useId();
  return (
    <ModulePage id="undo_close">
      {(ctx) => {
        const listOn = on(ctx.settings.list_enabled);
        return (
          <>
            <ActivationGroup ctx={ctx} />
            <Group title={l10n.getString("uc-group-list")}>
              <SwitchRow
                label={l10n.getString("uc-list-enabled")}
                hint={l10n.getString("uc-list-enabled-hint")}
                checked={listOn}
                onChange={(v) => ctx.update({ list_enabled: v })}
              />
              <div className="row" data-disabled={!listOn}>
                <div className="row-text">
                  <span className="row-label" id={listLabelId}>
                    {l10n.getString("uc-list-hotkey")}
                  </span>
                  <span className="row-hint" id={listHintId}>
                    {l10n.getString("hotkey-hint")}
                  </span>
                </div>
                <div className="row-control">
                  <HotkeyRecorder
                    module="undo_close"
                    value={str(ctx.settings.list_hotkey, str(ctx.module.defaults.list_hotkey, ""))}
                    defaultValue={str(ctx.module.defaults.list_hotkey, "")}
                    onChange={(hotkey) => ctx.update({ list_hotkey: hotkey })}
                    disabled={ctx.disabled || !listOn}
                    hintId={listHintId}
                  />
                </div>
              </div>
              <Row label={l10n.getString("uc-max-entries")} hint={l10n.getString("uc-max-entries-hint")} htmlFor={maxId}>
                <NumberInput
                  id={maxId}
                  min={1}
                  max={50}
                  value={num(ctx.settings.max_entries, 10)}
                  onChange={(v) => ctx.update({ max_entries: v })}
                />
              </Row>
              <TrayRow ctx={ctx} prefix="uc" settingKey="tray_entries" />
            </Group>
            <Group title={l10n.getString("uc-group-what")}>
              <SwitchRow
                label={l10n.getString("uc-include-explorer")}
                hint={l10n.getString("uc-include-explorer-hint")}
                checked={on(ctx.settings.include_explorer)}
                onChange={(v) => ctx.update({ include_explorer: v })}
              />
              <SwitchRow
                label={l10n.getString("uc-include-apps")}
                hint={l10n.getString("uc-include-apps-hint")}
                checked={on(ctx.settings.include_apps)}
                onChange={(v) => ctx.update({ include_apps: v })}
              />
              <Row label={l10n.getString("uc-exclusions")} hint={l10n.getString("uc-exclusions-hint")} htmlFor={exclId} stacked>
                <ExclusionList
                  id={exclId}
                  placeholder="keepass.exe"
                  value={Array.isArray(ctx.settings.excluded_apps) ? (ctx.settings.excluded_apps as string[]) : []}
                  onChange={(apps) => ctx.update({ excluded_apps: apps })}
                />
              </Row>
            </Group>
            <p className="page-note">{l10n.getString("uc-privacy-note")}</p>
          </>
        );
      }}
    </ModulePage>
  );
}

// ---------------------------------------------------------------------------

export function DiskMapPage() {
  const { l10n } = useLocalization();
  return (
    <ModulePage id="disk_map">
      {(ctx) => (
        <>
          <ActivationGroup ctx={ctx} />
          <Group title={l10n.getString("dm-group-integration")}>
            <SwitchRow
              label={l10n.getString("dm-context-menu")}
              hint={l10n.getString("dm-context-menu-hint")}
              checked={on(ctx.settings.context_menu)}
              onChange={(v) => ctx.update({ context_menu: v })}
            />
            <TrayRow ctx={ctx} prefix="dm" />
          </Group>
          <Group title={l10n.getString("dm-group-scan")}>
            <Row label={l10n.getString("dm-chart")}>
              <Segmented
                label={l10n.getString("dm-chart")}
                value={str(ctx.settings.chart, "treemap") as "treemap" | "sunburst"}
                options={[
                  { value: "treemap", label: l10n.getString("dm-chart-treemap") },
                  { value: "sunburst", label: l10n.getString("dm-chart-sunburst") },
                ]}
                onChange={(v) => ctx.update({ chart: v })}
              />
            </Row>
            <SwitchRow
              label={l10n.getString("dm-show-hidden")}
              hint={l10n.getString("dm-show-hidden-hint")}
              checked={on(ctx.settings.show_hidden)}
              onChange={(v) => ctx.update({ show_hidden: v })}
            />
          </Group>
        </>
      )}
    </ModulePage>
  );
}

// ---------------------------------------------------------------------------

export function PortInspectorPage() {
  const { l10n } = useLocalization();
  const secondsId = useId();
  return (
    <ModulePage id="port_inspector">
      {(ctx) => {
        const auto = on(ctx.settings.auto_refresh);
        return (
          <>
            <ActivationGroup ctx={ctx} />
            <Group title={l10n.getString("pi-group-list")}>
              <SwitchRow
                label={l10n.getString("pi-auto-refresh")}
                checked={auto}
                onChange={(v) => ctx.update({ auto_refresh: v })}
              />
              <Row label={l10n.getString("pi-refresh-seconds")} htmlFor={secondsId} disabled={!auto}>
                <NumberInput
                  id={secondsId}
                  min={1}
                  max={60}
                  value={num(ctx.settings.refresh_seconds, 3)}
                  onChange={(v) => ctx.update({ refresh_seconds: v })}
                  disabled={!auto}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("pi-show-tcp")}
                checked={on(ctx.settings.show_tcp)}
                onChange={(v) => ctx.update({ show_tcp: v })}
              />
              <SwitchRow
                label={l10n.getString("pi-show-udp")}
                checked={on(ctx.settings.show_udp)}
                onChange={(v) => ctx.update({ show_udp: v })}
              />
              <SwitchRow
                label={l10n.getString("pi-listening-only")}
                hint={l10n.getString("pi-listening-only-hint")}
                checked={on(ctx.settings.listening_only, false)}
                onChange={(v) => ctx.update({ listening_only: v })}
              />
              <TrayRow ctx={ctx} prefix="pi" />
            </Group>
            <p className="page-note">{l10n.getString("pi-admin-note")}</p>
          </>
        );
      }}
    </ModulePage>
  );
}

// ---------------------------------------------------------------------------

/** Preset minutes as "1, 5, 10"; saved as a sorted list of 1–1440. */
function PresetList(props: { id: string; value: number[]; onChange: (v: number[]) => void; disabled?: boolean }) {
  const joined = props.value.join(", ");
  const [text, setText] = useState(joined);
  useEffect(() => {
    setText((t) => (parsePresets(t).join(", ") === joined ? t : joined));
  }, [joined]);
  return (
    <input
      id={props.id}
      className="text-input"
      dir="ltr"
      inputMode="numeric"
      spellCheck={false}
      value={text}
      disabled={props.disabled}
      placeholder="1, 5, 10, 25"
      onChange={(e) => {
        setText(e.target.value);
        const list = parsePresets(e.target.value);
        if (list.length) props.onChange(list);
      }}
    />
  );
}

export function parsePresets(text: string): number[] {
  const western = text.replace(/[٠-٩]/g, (d) => String(d.charCodeAt(0) - 0x0660));
  const set = new Set<number>();
  for (const part of western.split(/[,\s،]+/)) {
    const n = Math.round(Number(part));
    if (part && Number.isFinite(n) && n >= 1 && n <= 1440) set.add(n);
  }
  return [...set].sort((a, b) => a - b).slice(0, 8);
}

export function TimersPage() {
  const { l10n } = useLocalization();
  const ids = { work: useId(), short: useId(), long: useId(), cycles: useId(), presets: useId(), digits: useId() };
  return (
    <ModulePage id="timers">
      {(ctx) => (
        <>
          <ActivationGroup ctx={ctx} />
          <Group title={l10n.getString("tm-group-countdown")}>
            <Row label={l10n.getString("tm-presets")} hint={l10n.getString("tm-presets-hint")} htmlFor={ids.presets}>
              <PresetList
                id={ids.presets}
                value={Array.isArray(ctx.settings.presets) ? (ctx.settings.presets as number[]) : [1, 5, 10, 15, 25, 45]}
                onChange={(presets) => ctx.update({ presets })}
                disabled={ctx.disabled}
              />
            </Row>
            <TrayRow ctx={ctx} prefix="tm" />
          </Group>
          <Group title={l10n.getString("tm-group-pomodoro")}>
            <Row label={l10n.getString("tm-work-min")} htmlFor={ids.work}>
              <NumberInput id={ids.work} min={1} max={180} value={num(ctx.settings.work_min, 25)} onChange={(v) => ctx.update({ work_min: v })} />
            </Row>
            <Row label={l10n.getString("tm-short-break-min")} htmlFor={ids.short}>
              <NumberInput id={ids.short} min={1} max={60} value={num(ctx.settings.short_break_min, 5)} onChange={(v) => ctx.update({ short_break_min: v })} />
            </Row>
            <Row label={l10n.getString("tm-long-break-min")} htmlFor={ids.long}>
              <NumberInput id={ids.long} min={1} max={120} value={num(ctx.settings.long_break_min, 15)} onChange={(v) => ctx.update({ long_break_min: v })} />
            </Row>
            <Row label={l10n.getString("tm-cycles")} hint={l10n.getString("tm-cycles-hint")} htmlFor={ids.cycles}>
              <NumberInput id={ids.cycles} min={1} max={12} value={num(ctx.settings.cycles, 4)} onChange={(v) => ctx.update({ cycles: v })} />
            </Row>
            <SwitchRow
              label={l10n.getString("tm-auto-start")}
              hint={l10n.getString("tm-auto-start-hint")}
              checked={on(ctx.settings.auto_start, false)}
              onChange={(v) => ctx.update({ auto_start: v })}
            />
          </Group>
          <Group title={l10n.getString("tm-group-alerts")}>
            <SwitchRow label={l10n.getString("tm-sound")} checked={on(ctx.settings.sound)} onChange={(v) => ctx.update({ sound: v })} />
            <SwitchRow
              label={l10n.getString("tm-notification")}
              hint={l10n.getString("tm-notification-hint")}
              checked={on(ctx.settings.notification)}
              onChange={(v) => ctx.update({ notification: v })}
            />
          </Group>
          <Group title={l10n.getString("tm-group-window")}>
            <SwitchRow
              label={l10n.getString("tm-always-on-top")}
              checked={on(ctx.settings.always_on_top)}
              onChange={(v) => ctx.update({ always_on_top: v })}
            />
            <SwitchRow
              label={l10n.getString("tm-click-through")}
              hint={l10n.getString("tm-click-through-hint")}
              checked={on(ctx.settings.click_through, false)}
              onChange={(v) => ctx.update({ click_through: v })}
            />
            <Row label={l10n.getString("tm-digits")} htmlFor={ids.digits}>
              <Select
                id={ids.digits}
                value={str(ctx.settings.digits, "auto") as "auto" | "latin" | "arabic_indic"}
                options={[
                  { value: "auto", label: l10n.getString("tm-digits-auto") },
                  { value: "latin", label: l10n.getString("tm-digits-latin") },
                  { value: "arabic_indic", label: l10n.getString("tm-digits-arabic") },
                ]}
                onChange={(v) => ctx.update({ digits: v })}
              />
            </Row>
          </Group>
        </>
      )}
    </ModulePage>
  );
}
