// System Info settings: the device-info window and the performance bar,
// each with its own switch, shortcut and tray entry, plus which readings
// the bar shows. Keys match `system_info::default_settings()` in
// `crates/modules/utilities`.

import { useLocalization } from "@fluent/react";
import { useId } from "react";
import { api } from "../api";
import { Button, Group, Row, Select, SwitchRow } from "../components/Controls";
import { ExternalIcon } from "../components/Icons";
import { useStore } from "../store";
import { HotkeyRow, ModulePage } from "./ModulePage";

const on = (v: unknown, fallback = true) => (typeof v === "boolean" ? v : fallback);

const METRICS = ["cpu", "memory", "network", "gpu", "gpu_temp", "disk", "disk_temp"] as const;
const OFF_BY_DEFAULT: readonly string[] = ["gpu_temp", "disk", "disk_temp"];
const REFRESH = ["500", "1000", "2000", "5000"] as const;

export function SystemInfoPage() {
  const { l10n } = useLocalization();
  const { state, toast } = useStore();
  const refreshId = useId();
  const t = (id: string) => l10n.getString(id);
  const run = (action: string) =>
    api
      .runAction("system_info", action)
      .then((ok) => {
        if (!ok) toast("error", t("home-runner-needed"));
      })
      .catch((e) => toast("error", l10n.getString("action-failed", { error: String(e) })));

  return (
    <ModulePage id="system_info">
      {(ctx) => {
        const info = on(ctx.settings.info_enabled);
        const bar = on(ctx.settings.bar_enabled);
        const runner = state.runtime.runner_running;
        return (
          <>
            <Group title={t("si-group-info")}>
              <SwitchRow
                label={t("si-info-enabled")}
                hint={t("si-info-enabled-hint")}
                checked={info}
                onChange={(v) => ctx.update({ info_enabled: v })}
              />
              <HotkeyRow ctx={ctx} field="hotkey" disabled={!info} />
              <SwitchRow
                label={t("si-tray-entry")}
                hint={t("si-tray-hint")}
                checked={on(ctx.settings.tray_entry)}
                onChange={(v) => ctx.update({ tray_entry: v })}
                disabled={!info}
              />
              <SwitchRow
                label={t("si-show-serials-setting")}
                hint={t("si-show-serials-hint")}
                checked={on(ctx.settings.show_serials, false)}
                onChange={(v) => ctx.update({ show_serials: v })}
                disabled={!info}
              />
              <SwitchRow
                label={t("si-sensors-setting")}
                hint={t("si-sensors-hint")}
                checked={on(ctx.settings.info_sensors)}
                onChange={(v) => ctx.update({ info_sensors: v })}
                disabled={!info}
              />
              <Row label={t("si-open-now")} hint={t("si-open-now-hint")} disabled={!info}>
                <Button onClick={() => run("open")} disabled={!info || ctx.disabled || !runner}>
                  {t("si-open-button")}
                  <ExternalIcon />
                </Button>
              </Row>
            </Group>

            <Group title={t("pb-group")}>
              <SwitchRow
                label={t("pb-enabled")}
                hint={t("pb-enabled-hint")}
                checked={bar}
                onChange={(v) => ctx.update({ bar_enabled: v })}
              />
              <HotkeyRow ctx={ctx} field="bar_hotkey" disabled={!bar} />
              <SwitchRow
                label={t("pb-tray-entry")}
                checked={on(ctx.settings.bar_tray_entry)}
                onChange={(v) => ctx.update({ bar_tray_entry: v })}
                disabled={!bar}
              />
              <SwitchRow
                label={t("pb-at-startup")}
                hint={t("pb-at-startup-hint")}
                checked={on(ctx.settings.bar_at_startup, false)}
                onChange={(v) => ctx.update({ bar_at_startup: v })}
                disabled={!bar}
              />
              <Row label={t("pb-toggle-now")} disabled={!bar}>
                <Button onClick={() => run("bar")} disabled={!bar || ctx.disabled || !runner}>
                  {t("pb-toggle-button")}
                </Button>
              </Row>
            </Group>

            <Group title={t("pb-group-readings")}>
              {METRICS.map((m) => (
                <SwitchRow
                  key={m}
                  label={t(`pb-show-${m}`)}
                  hint={m.endsWith("_temp") ? t(`pb-show-${m}-hint`) : undefined}
                  checked={on(ctx.settings[`bar_${m}`], !OFF_BY_DEFAULT.includes(m))}
                  onChange={(v) => ctx.update({ [`bar_${m}`]: v })}
                  disabled={!bar}
                />
              ))}
              <SwitchRow
                label={t("pb-labels")}
                hint={t("pb-labels-hint")}
                checked={on(ctx.settings.bar_labels)}
                onChange={(v) => ctx.update({ bar_labels: v })}
                disabled={!bar}
              />
              <Row label={t("pb-refresh")} htmlFor={refreshId} disabled={!bar}>
                <Select
                  id={refreshId}
                  value={String(ctx.settings.bar_refresh_ms ?? 1000) as (typeof REFRESH)[number]}
                  options={REFRESH.map((v) => ({ value: v, label: l10n.getString(`pb-refresh-${v}`) }))}
                  onChange={(v) => ctx.update({ bar_refresh_ms: Number(v) })}
                  disabled={!bar}
                />
              </Row>
              <SwitchRow
                label={t("pb-click-through")}
                hint={t("pb-click-through-hint")}
                checked={on(ctx.settings.bar_click_through, false)}
                onChange={(v) => ctx.update({ bar_click_through: v })}
                disabled={!bar}
              />
            </Group>
          </>
        );
      }}
    </ModulePage>
  );
}
