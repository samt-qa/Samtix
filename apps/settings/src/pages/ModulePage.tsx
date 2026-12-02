// Shared layout for every tool page, like PowerToys' module pages: short
// description + illustration, the enable switch, then the
// setting groups (greyed out while the tool is off or unsupported).

import { useLocalization } from "@fluent/react";
import { useId, type ReactNode } from "react";
import type { ModuleId, ModuleState, Settings } from "../api";
import { Group, Row, Switch } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { KeyboardIcon, ModuleIcon, WarningIcon } from "../components/Icons";
import { Illustration } from "../components/Illustrations";
import { isEnabled, useStore } from "../store";

export interface ModuleCtx {
  module: ModuleState;
  settings: Settings;
  update: (patch: Settings) => void;
  disabled: boolean;
}

export function ModulePage(props: { id: ModuleId; children: (ctx: ModuleCtx) => ReactNode }) {
  const { l10n } = useLocalization();
  const { state, updateModule, setModuleEnabled } = useStore();
  const switchId = useId();
  const module = state.modules.find((m) => m.id === props.id);
  if (!module) return null;
  const name = l10n.getString(`module-${props.id}`);
  const enabled = isEnabled(state.general, props.id);
  const disabled = !module.supported || !enabled;

  return (
    <div className="page">
      <header className="module-hero">
        <div className="module-hero-text">
          <div className="page-title-line">
            <span className="hero-icon" data-on={enabled && module.supported}>
              <ModuleIcon id={props.id} size={22} />
            </span>
            <h1 className="page-title">{name}</h1>
          </div>
          <p className="page-desc">{l10n.getString(`module-${props.id}-desc`)}</p>
        </div>
        <div className="module-hero-art">
          <Illustration id={props.id} />
        </div>
      </header>

      {!module.supported && (
        <div className="notice" role="status">
          <WarningIcon />
          <span>{l10n.getString("unsupported-os")}</span>
        </div>
      )}

      <section className="group">
        <div className="group-body">
          <Row
            icon={<ModuleIcon id={props.id} />}
            label={l10n.getString("module-enable", { name })}
            htmlFor={switchId}
            hint={!enabled && module.supported ? l10n.getString("module-off-note") : undefined}
            disabled={!module.supported}
          >
            <Switch
              id={switchId}
              label={l10n.getString("module-enable", { name })}
              checked={enabled && module.supported}
              disabled={!module.supported}
              onChange={(v) => setModuleEnabled(props.id, v)}
            />
          </Row>
        </div>
      </section>

      <fieldset className="module-settings" disabled={disabled}>
        {props.children({
          module,
          settings: module.settings,
          update: (patch) => updateModule(props.id, patch),
          disabled,
        })}
      </fieldset>
    </div>
  );
}

/** The "Activation" group with the shortcut recorder, used by tools that have one. */
export function ActivationGroup({ ctx }: { ctx: ModuleCtx }) {
  const { l10n } = useLocalization();
  return (
    <Group title={l10n.getString("group-activation")}>
      <HotkeyRow ctx={ctx} field="hotkey" />
    </Group>
  );
}

/** A shortcut recorder row for the setting `field` (`hotkey`, `ghost_hotkey`, ...). */
export function HotkeyRow(props: { ctx: ModuleCtx; field: string; disabled?: boolean }) {
  const { l10n } = useLocalization();
  const labelId = useId();
  const hintId = useId();
  const { ctx, field } = props;
  const fallback = String(ctx.module.defaults[field] ?? "");
  const value = String(ctx.settings[field] ?? fallback);
  return (
    <div className="row" data-disabled={props.disabled ?? false}>
      <span className="row-icon">
        <KeyboardIcon />
      </span>
      <div className="row-text">
        <span className="row-label" id={labelId}>
          {l10n.getString("hotkey-label")}
        </span>
        <span className="row-hint" id={hintId}>
          {l10n.getString("hotkey-hint")}
        </span>
      </div>
      <div className="row-control">
        <HotkeyRecorder
          module={ctx.module.id}
          field={field}
          value={value}
          defaultValue={fallback}
          onChange={(hotkey) => ctx.update({ [field]: hotkey })}
          disabled={ctx.disabled || props.disabled}
          hintId={hintId}
        />
      </div>
    </div>
  );
}
