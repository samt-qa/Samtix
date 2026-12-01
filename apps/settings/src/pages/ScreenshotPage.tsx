// Screenshot page. Setting keys match `default_settings()` in
// `crates/modules/screenshot/src/config.rs`. Every capture and every step
// after a capture has its own switch.

import { useLocalization } from "@fluent/react";
import { useId } from "react";
import { api } from "../api";
import { Button, Group, Row, Segmented, Select, Slider, SwitchRow } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { WarningIcon } from "../components/Icons";
import { sameHotkey } from "../hotkeys";
import { isEnabled, useStore } from "../store";
import { ModulePage, type ModuleCtx } from "./ModulePage";

const bool = (v: unknown) => v === true;
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);
const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);

const DEFAULT_PATTERN = "Screenshot {date} {time}";
const TOKENS = ["{date}", "{time}", "{year}", "{month}", "{day}", "{hour}", "{minute}", "{second}"];
/** Windows Settings page with "Use the Print screen key to open screen capture". */
const KEYBOARD_SETTINGS = "ms-settings:easeofaccess-keyboard";

type Scope = "cursor_monitor" | "all_monitors";
type Location = "desktop" | "screenshots" | "custom";
type Format = "png" | "jpeg";
type Action = "region" | "fullscreen" | "window";
type FolderFormat = "ask" | "png" | "jpeg";

/** Same expansion and clean-up as `naming::render` on the Rust side. */
export function previewName(pattern: string, now: Date): string {
  const p2 = (n: number) => String(n).padStart(2, "0");
  const y = String(now.getFullYear()).padStart(4, "0");
  const [mo, d, h, mi, s] = [now.getMonth() + 1, now.getDate(), now.getHours(), now.getMinutes(), now.getSeconds()].map(p2);
  const expanded = (pattern.trim() || DEFAULT_PATTERN)
    .replaceAll("{date}", `${y}-${mo}-${d}`)
    .replaceAll("{time}", `${h}-${mi}-${s}`)
    .replaceAll("{year}", y)
    .replaceAll("{month}", mo)
    .replaceAll("{day}", d)
    .replaceAll("{hour}", h)
    .replaceAll("{minute}", mi)
    .replaceAll("{second}", s);
  // eslint-disable-next-line no-control-regex
  const clean = [...expanded.replace(/[<>:"/\\|?*\u0000-\u001f]/g, "-")].slice(0, 180).join("");
  return clean.trim().replace(/[. ]+$/, "") || "Screenshot";
}

/** One capture: its switch and, when on, its shortcut. */
function CaptureRow(props: {
  ctx: ModuleCtx;
  label: string;
  hint?: string;
  enabledKey: string;
  hotkeyKey: string;
  duplicate: boolean;
}) {
  const { l10n } = useLocalization();
  const hintId = useId();
  const { ctx } = props;
  const on = bool(ctx.settings[props.enabledKey]);
  const value = str(ctx.settings[props.hotkeyKey], str(ctx.module.defaults[props.hotkeyKey], ""));
  return (
    <>
      <SwitchRow
        label={props.label}
        hint={props.hint}
        checked={on}
        onChange={(v) => ctx.update({ [props.enabledKey]: v })}
      />
      <div className="row" data-disabled={!on}>
        <div className="row-text">
          <span className="row-label">{l10n.getString("hotkey-label")}</span>
          <span className="row-hint" id={hintId}>
            {props.duplicate ? l10n.getString("ss-hotkey-duplicate") : l10n.getString("hotkey-hint")}
          </span>
        </div>
        <div className="row-control">
          <HotkeyRecorder
            module="screenshot"
            value={value}
            defaultValue={str(ctx.module.defaults[props.hotkeyKey], "")}
            onChange={(hotkey) => ctx.update({ [props.hotkeyKey]: hotkey })}
            disabled={ctx.disabled || !on}
            hintId={hintId}
          />
        </div>
      </div>
    </>
  );
}

export function ScreenshotPage() {
  const { l10n } = useLocalization();
  const { state } = useStore();
  const psActionId = useId();
  const patternId = useId();
  const qualityId = useId();
  const pasteFormatId = useId();
  const tokensId = useId();

  return (
    <ModulePage id="screenshot">
      {(ctx) => {
        const s = ctx.settings;
        const region = bool(s.region_enabled);
        const full = bool(s.fullscreen_enabled);
        const win = bool(s.window_enabled);
        const ps = bool(s.print_screen);
        const autoSave = bool(s.auto_save);
        const copy = bool(s.copy_to_clipboard);
        const location = str(s.save_location, "desktop") as Location;
        const custom = str(s.custom_folder, "");
        const format = str(s.format, "png") as Format;
        const quality = num(s.jpeg_quality, 90);
        const pattern = str(s.file_name_pattern, DEFAULT_PATTERN);

        // Two captures on the same shortcut: only one of them can register.
        const keys: [boolean, string][] = [
          [region, str(s.hotkey, "")],
          [full, str(s.hotkey_fullscreen, "")],
          [win, str(s.hotkey_window, "")],
        ];
        const dup = (i: number) =>
          keys[i][0] && keys.some(([on, k], j) => j !== i && on && sameHotkey(k, keys[i][1]));

        const psTaken =
          ps &&
          isEnabled(state.general, "screenshot") &&
          (state.runtime.runner?.hotkey_conflicts?.screenshot ?? []).some((h) => sameHotkey(h, "PrintScreen"));
        const noCapture = !region && !full && !win && !ps;
        const noOutput = !autoSave && !copy;

        const pickFolder = async () => {
          const p = await api.pickFolder().catch(() => null);
          if (p) ctx.update({ custom_folder: p, save_location: "custom" });
        };

        return (
          <>
            {(noCapture || noOutput) && (
              <div className="notice" role="status">
                <WarningIcon />
                <span>{l10n.getString(noCapture ? "ss-warn-no-capture" : "ss-warn-no-output")}</span>
              </div>
            )}

            <Group title={l10n.getString("ss-group-captures")}>
              <CaptureRow
                ctx={ctx}
                label={l10n.getString("ss-region")}
                hint={l10n.getString("ss-region-hint")}
                enabledKey="region_enabled"
                hotkeyKey="hotkey"
                duplicate={dup(0)}
              />
              <SwitchRow
                label={l10n.getString("ss-magnifier")}
                hint={l10n.getString("ss-magnifier-hint")}
                checked={bool(s.magnifier)}
                disabled={!region}
                onChange={(v) => ctx.update({ magnifier: v })}
              />
              <CaptureRow
                ctx={ctx}
                label={l10n.getString("ss-fullscreen")}
                enabledKey="fullscreen_enabled"
                hotkeyKey="hotkey_fullscreen"
                duplicate={dup(1)}
              />
              <Row label={l10n.getString("ss-fullscreen-scope")} disabled={!full} stacked>
                <Segmented<Scope>
                  label={l10n.getString("ss-fullscreen-scope")}
                  value={str(s.fullscreen_scope, "cursor_monitor") as Scope}
                  disabled={!full}
                  options={[
                    { value: "cursor_monitor", label: l10n.getString("ss-scope-cursor") },
                    { value: "all_monitors", label: l10n.getString("ss-scope-all") },
                  ]}
                  onChange={(v) => ctx.update({ fullscreen_scope: v })}
                />
              </Row>
              <CaptureRow
                ctx={ctx}
                label={l10n.getString("ss-window")}
                hint={l10n.getString("ss-window-hint")}
                enabledKey="window_enabled"
                hotkeyKey="hotkey_window"
                duplicate={dup(2)}
              />
            </Group>

            <Group title={l10n.getString("ss-group-print-screen")}>
              <SwitchRow
                label={l10n.getString("ss-print-screen")}
                hint={l10n.getString("ss-print-screen-hint")}
                checked={ps}
                onChange={(v) => ctx.update({ print_screen: v })}
              />
              <Row label={l10n.getString("ss-print-screen-action")} htmlFor={psActionId} disabled={!ps}>
                <Select<Action>
                  id={psActionId}
                  value={str(s.print_screen_action, "region") as Action}
                  disabled={!ps}
                  options={[
                    { value: "region", label: l10n.getString("ss-region") },
                    { value: "fullscreen", label: l10n.getString("ss-fullscreen") },
                    { value: "window", label: l10n.getString("ss-window") },
                  ]}
                  onChange={(v) => ctx.update({ print_screen_action: v })}
                />
              </Row>
              {psTaken && (
                <div className="notice" role="alert">
                  <WarningIcon />
                  <span style={{ flex: 1 }}>{l10n.getString("ss-print-screen-taken")}</span>
                  <Button onClick={() => api.openUrl(KEYBOARD_SETTINGS).catch(() => {})}>
                    {l10n.getString("ss-print-screen-open-settings")}
                  </Button>
                </div>
              )}
            </Group>

            <Group title={l10n.getString("ss-group-save")}>
              <SwitchRow
                label={l10n.getString("ss-auto-save")}
                checked={autoSave}
                onChange={(v) => ctx.update({ auto_save: v })}
              />
              <Row label={l10n.getString("ss-location")} disabled={!autoSave} stacked>
                <Segmented<Location>
                  label={l10n.getString("ss-location")}
                  value={location}
                  disabled={!autoSave}
                  options={[
                    { value: "desktop", label: l10n.getString("ss-location-desktop") },
                    { value: "screenshots", label: l10n.getString("ss-location-screenshots") },
                    { value: "custom", label: l10n.getString("ss-location-custom") },
                  ]}
                  onChange={(v) => (v === "custom" && !custom ? void pickFolder() : ctx.update({ save_location: v }))}
                />
              </Row>
              {location === "custom" && (
                <Row
                  label={l10n.getString("ss-custom-folder")}
                  disabled={!autoSave}
                  hint={
                    custom ? (
                      <bdi dir="ltr" className="path">
                        {custom}
                      </bdi>
                    ) : (
                      l10n.getString("ss-custom-folder-none")
                    )
                  }
                >
                  <Button onClick={() => void pickFolder()} disabled={!autoSave}>
                    {l10n.getString("ss-browse")}
                  </Button>
                </Row>
              )}
              <Row
                label={l10n.getString("ss-pattern")}
                htmlFor={patternId}
                disabled={!autoSave}
                stacked
                hint={
                  <>
                    <span id={tokensId}>
                      {l10n.getString("ss-pattern-tokens")}{" "}
                      <bdi dir="ltr" className="path">
                        {TOKENS.join(" ")}
                      </bdi>
                    </span>
                    <br />
                    {l10n.getString("ss-pattern-preview")}{" "}
                    <bdi dir="auto" className="path">
                      {previewName(pattern, new Date())}.{format === "jpeg" ? "jpg" : "png"}
                    </bdi>
                  </>
                }
              >
                <input
                  id={patternId}
                  className="select cp-input"
                  dir="auto"
                  spellCheck={false}
                  maxLength={200}
                  value={pattern}
                  disabled={!autoSave}
                  aria-describedby={tokensId}
                  onChange={(e) => ctx.update({ file_name_pattern: e.target.value })}
                />
              </Row>
            </Group>

            <Group title={l10n.getString("ss-group-format")}>
              <Row label={l10n.getString("ss-format")} hint={l10n.getString("ss-format-hint")} stacked>
                <Segmented<Format>
                  label={l10n.getString("ss-format")}
                  value={format}
                  options={[
                    { value: "png", label: "PNG" },
                    { value: "jpeg", label: "JPEG" },
                  ]}
                  onChange={(v) => ctx.update({ format: v })}
                />
              </Row>
              <Row label={l10n.getString("ss-jpeg-quality")} htmlFor={qualityId} disabled={format !== "jpeg"}>
                <Slider
                  id={qualityId}
                  min={10}
                  max={100}
                  step={5}
                  value={quality}
                  disabled={format !== "jpeg"}
                  display={l10n.getString("unit-percent", { value: quality })}
                  onChange={(v) => ctx.update({ jpeg_quality: v })}
                />
              </Row>
            </Group>

            <Group title={l10n.getString("ss-group-clipboard")}>
              <SwitchRow
                label={l10n.getString("ss-copy")}
                hint={l10n.getString("ss-copy-hint")}
                checked={copy}
                onChange={(v) => ctx.update({ copy_to_clipboard: v })}
              />
              <SwitchRow
                label={l10n.getString("ss-paste-as-file")}
                hint={l10n.getString("ss-paste-as-file-hint")}
                checked={bool(s.paste_as_file)}
                disabled={!copy}
                onChange={(v) => ctx.update({ paste_as_file: v })}
              />
              <Row
                label={l10n.getString("ss-paste-folder-format")}
                htmlFor={pasteFormatId}
                disabled={!copy || !bool(s.paste_as_file)}
              >
                <Select<FolderFormat>
                  id={pasteFormatId}
                  value={str(s.paste_folder_format, "ask") as FolderFormat}
                  disabled={!copy || !bool(s.paste_as_file)}
                  options={[
                    { value: "ask", label: l10n.getString("ss-paste-ask") },
                    { value: "png", label: l10n.getString("ss-paste-png") },
                    { value: "jpeg", label: l10n.getString("ss-paste-jpeg") },
                  ]}
                  onChange={(v) => ctx.update({ paste_folder_format: v })}
                />
              </Row>
            </Group>

            <Group title={l10n.getString("ss-group-after")}>
              <SwitchRow
                label={l10n.getString("ss-notification")}
                hint={l10n.getString("ss-notification-hint")}
                checked={bool(s.notification)}
                onChange={(v) => ctx.update({ notification: v })}
              />
              <SwitchRow
                label={l10n.getString("ss-sound")}
                checked={bool(s.sound)}
                onChange={(v) => ctx.update({ sound: v })}
              />
            </Group>
          </>
        );
      }}
    </ModulePage>
  );
}
