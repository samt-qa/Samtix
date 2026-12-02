// Settings page of the Drop Shelf. Setting keys match
// `DropShelfConfig::to_settings()` in `crates/drop-shelf-core`.

import { useLocalization } from "@fluent/react";
import { useId } from "react";
import { api } from "../api";
import { Button, Group, NumberInput, Row, Segmented, SwitchRow } from "../components/Controls";
import { HotkeyRow, ModulePage } from "./ModulePage";

type Sensitivity = "low" | "medium" | "high";

const on = (v: unknown, fallback = true) => (typeof v === "boolean" ? v : fallback);
const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

const DEFAULT_FOLDER = String.raw`%LOCALAPPDATA%\Samtix\Drop Shelf`;

export function DropShelfPage() {
  const { l10n } = useLocalization();
  const daysId = useId();
  return (
    <ModulePage id="drop_shelf">
      {(ctx) => {
        const s = ctx.settings;
        const shake = on(s.shake_enabled);
        const hotkey = on(s.hotkey_enabled);
        const autoClean = on(s.auto_clean);
        const folder = str(s.folder, "").trim();
        const sensitivity = str(s.shake_sensitivity, "medium") as Sensitivity;

        const pickFolder = async () => {
          const p = await api.pickFolder().catch(() => null);
          if (p) ctx.update({ folder: p });
        };

        return (
          <>
            <Group title={l10n.getString("ds-group-open")}>
              <SwitchRow
                label={l10n.getString("ds-shake")}
                hint={l10n.getString("ds-shake-hint")}
                checked={shake}
                onChange={(v) => ctx.update({ shake_enabled: v })}
              />
              <Row label={l10n.getString("ds-sensitivity")} disabled={!shake}>
                <Segmented<Sensitivity>
                  label={l10n.getString("ds-sensitivity")}
                  value={sensitivity}
                  disabled={!shake}
                  options={[
                    { value: "low", label: l10n.getString("ds-sensitivity-low") },
                    { value: "medium", label: l10n.getString("ds-sensitivity-medium") },
                    { value: "high", label: l10n.getString("ds-sensitivity-high") },
                  ]}
                  onChange={(v) => ctx.update({ shake_sensitivity: v })}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("ds-require-drag")}
                hint={l10n.getString("ds-require-drag-hint")}
                checked={on(s.shake_require_drag)}
                disabled={!shake}
                onChange={(v) => ctx.update({ shake_require_drag: v })}
              />
              <SwitchRow
                label={l10n.getString("ds-hotkey-enabled")}
                hint={l10n.getString("ds-hotkey-enabled-hint")}
                checked={hotkey}
                onChange={(v) => ctx.update({ hotkey_enabled: v })}
              />
              <HotkeyRow ctx={ctx} field="hotkey" disabled={!hotkey} />
              <SwitchRow
                label={l10n.getString("ds-tray-entry")}
                hint={l10n.getString("ds-tray-hint")}
                checked={on(s.tray_entry)}
                onChange={(v) => ctx.update({ tray_entry: v })}
              />
            </Group>

            <Group title={l10n.getString("ds-group-items")}>
              <SwitchRow
                label={l10n.getString("ds-copy-files")}
                hint={l10n.getString("ds-copy-files-hint")}
                checked={on(s.copy_files, false)}
                onChange={(v) => ctx.update({ copy_files: v })}
              />
              <SwitchRow
                label={l10n.getString("ds-remove-after")}
                hint={l10n.getString("ds-remove-after-hint")}
                checked={on(s.remove_after_drag_out)}
                onChange={(v) => ctx.update({ remove_after_drag_out: v })}
              />
              <SwitchRow
                label={l10n.getString("ds-close-empty")}
                checked={on(s.close_when_empty)}
                onChange={(v) => ctx.update({ close_when_empty: v })}
              />
              <SwitchRow
                label={l10n.getString("ds-remember")}
                checked={on(s.remember_items)}
                onChange={(v) => ctx.update({ remember_items: v })}
              />
            </Group>

            <Group title={l10n.getString("ds-group-folder")}>
              <Row
                label={l10n.getString("ds-folder")}
                hint={
                  <>
                    {!folder && <>{l10n.getString("ds-folder-default")}: </>}
                    <bdi dir="ltr" className="path">
                      {folder || DEFAULT_FOLDER}
                    </bdi>
                  </>
                }
              >
                <div className="row-buttons">
                  {folder && (
                    <Button variant="ghost" onClick={() => ctx.update({ folder: "" })}>
                      {l10n.getString("ds-folder-reset")}
                    </Button>
                  )}
                  <Button onClick={() => void pickFolder()}>{l10n.getString("ds-browse")}</Button>
                </div>
              </Row>
              <SwitchRow
                label={l10n.getString("ds-auto-clean")}
                hint={l10n.getString("ds-auto-clean-hint")}
                checked={autoClean}
                onChange={(v) => ctx.update({ auto_clean: v })}
              />
              <Row label={l10n.getString("ds-auto-clean-days")} htmlFor={daysId} disabled={!autoClean}>
                <NumberInput
                  id={daysId}
                  min={1}
                  max={365}
                  value={num(s.auto_clean_days, 7)}
                  disabled={!autoClean}
                  onChange={(v) => ctx.update({ auto_clean_days: v })}
                />
              </Row>
              <SwitchRow
                label={l10n.getString("ds-clean-on-clear")}
                hint={l10n.getString("ds-clean-on-clear-hint")}
                checked={on(s.clean_on_clear)}
                onChange={(v) => ctx.update({ clean_on_clear: v })}
              />
            </Group>
          </>
        );
      }}
    </ModulePage>
  );
}
