// Text Tools and Snippets pages. Setting keys match `TextToolsConfig` and
// `SnippetsConfig` in `crates/text-core/src/config.rs`.

import { useLocalization } from "@fluent/react";
import { useId } from "react";
import type { ModuleId, Settings } from "../api";
import { Button, Group, Row, Select, Switch, SwitchRow } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { actionKey, TEXT_ACTION_GROUPS } from "../textActions";
import { ArrowIcon } from "./ColorFormats";
import { ModulePage, type ModuleCtx } from "./ModulePage";

const bool = (v: unknown, fallback: boolean) => (typeof v === "boolean" ? v : fallback);
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

/** A shortcut row for any settings key of a tool. */
function HotkeyRow(props: {
  ctx: ModuleCtx;
  field: string;
  label: string;
  hint: string;
  disabled?: boolean;
}) {
  const labelId = useId();
  const hintId = useId();
  const { ctx, field } = props;
  const fallback = str(ctx.module.defaults[field], "");
  return (
    <div className="row" data-disabled={props.disabled ?? false}>
      <div className="row-text">
        <span className="row-label" id={labelId}>
          {props.label}
        </span>
        <span className="row-hint" id={hintId}>
          {props.hint}
        </span>
      </div>
      <div className="row-control">
        <HotkeyRecorder
          module={ctx.module.id}
          field={field}
          value={str(ctx.settings[field], fallback)}
          defaultValue={fallback}
          onChange={(hotkey) => ctx.update({ [field]: hotkey })}
          disabled={ctx.disabled || props.disabled}
          hintId={hintId}
        />
      </div>
    </div>
  );
}

export function TextToolsPage() {
  const { l10n } = useLocalization();
  return (
    <ModulePage id="text_tools">
      {(ctx) => {
        const on = (key: string, fallback = true) => bool(ctx.settings[key], fallback);
        const layoutOff = !on("layout_fix");
        const menuOff = !on("menu");
        return (
          <>
            <Group title={l10n.getString("tt-group-layout")}>
              <SwitchRow
                label={l10n.getString("tt-layout-fix")}
                hint={
                  <>
                    {l10n.getString("tt-layout-fix-hint")}{" "}
                    <bdi dir="ltr">dukd</bdi> {document.documentElement.dir === "rtl" ? "←" : "→"}{" "}
                    <bdi dir="rtl">يعني</bdi>
                  </>
                }
                checked={!layoutOff}
                onChange={(v) => ctx.update({ layout_fix: v })}
              />
              <HotkeyRow
                ctx={ctx}
                field="hotkey"
                label={l10n.getString("hotkey-label")}
                hint={l10n.getString("hotkey-hint")}
                disabled={layoutOff}
              />
              <SwitchRow
                label={l10n.getString("tt-layout-switch")}
                hint={l10n.getString("tt-layout-switch-hint")}
                checked={on("layout_switch")}
                disabled={layoutOff}
                onChange={(v) => ctx.update({ layout_switch: v })}
              />
              <SwitchRow
                label={l10n.getString("tt-layout-select-line")}
                hint={l10n.getString("tt-layout-select-line-hint")}
                checked={on("layout_select_line")}
                disabled={layoutOff}
                onChange={(v) => ctx.update({ layout_select_line: v })}
              />
            </Group>

            <Group title={l10n.getString("tt-group-menu")}>
              <SwitchRow
                label={l10n.getString("tt-menu")}
                hint={l10n.getString("tt-menu-hint")}
                checked={!menuOff}
                onChange={(v) => ctx.update({ menu: v })}
              />
              <HotkeyRow
                ctx={ctx}
                field="menu_hotkey"
                label={l10n.getString("hotkey-label")}
                hint={l10n.getString("hotkey-hint")}
                disabled={menuOff}
              />
            </Group>

            {TEXT_ACTION_GROUPS.map(({ group, actions }) => (
              <Group
                key={group}
                title={l10n.getString("tt-actions-of", { group: l10n.getString(`tt-group-${group}`) })}
              >
                {group === "developer" && (
                  <div className="row" data-disabled={menuOff}>
                    <span className="row-hint">{l10n.getString("tt-developer-hint")}</span>
                  </div>
                )}
                {actions.map((a) => (
                  <ActionRow key={a} ctx={ctx} action={a} developer={group === "developer"} disabled={menuOff} />
                ))}
              </Group>
            ))}
          </>
        );
      }}
    </ModulePage>
  );
}

const LETTER_OPTIONS = ["normalize_hamza", "normalize_taa_marbuta", "normalize_alef_maqsura"] as const;

function ActionRow(props: { ctx: ModuleCtx; action: string; developer: boolean; disabled: boolean }) {
  const { l10n } = useLocalization();
  const { ctx, action } = props;
  const key = actionKey(action);
  const checked = bool(ctx.settings[key], !props.developer);
  const label = l10n.getString(`tt-action-${action}`);
  return (
    <>
      <SwitchRow
        label={label}
        hint={l10n.getString(`tt-hint-${action}`)}
        checked={checked}
        disabled={props.disabled}
        onChange={(v) => ctx.update({ [key]: v })}
      />
      {action === "normalize_letters" &&
        LETTER_OPTIONS.map((opt) => (
          <div className="row tt-sub-row" key={opt} data-disabled={props.disabled || !checked}>
            <div className="row-text">
              <span className="row-label">{l10n.getString(`tt-${opt.replaceAll("_", "-")}`)}</span>
            </div>
            <div className="row-control">
              <Switch
                label={l10n.getString(`tt-${opt.replaceAll("_", "-")}`)}
                checked={bool(ctx.settings[opt], true)}
                disabled={props.disabled || !checked}
                onChange={(v) => ctx.update({ [opt]: v })}
              />
            </div>
          </div>
        ))}
    </>
  );
}

// ---------------------------------------------------------------------------
// Snippets

interface SnippetEntry {
  id: string;
  name: string;
  text: string;
  hotkey: string;
  enabled: boolean;
}

function snippetList(settings: Settings): SnippetEntry[] {
  const raw = Array.isArray(settings.snippets) ? (settings.snippets as Record<string, unknown>[]) : [];
  return raw.map((s, i) => ({
    id: str(s.id, "") || `auto-${i}`,
    name: str(s.name, ""),
    text: str(s.text, ""),
    hotkey: str(s.hotkey, ""),
    enabled: bool(s.enabled, true),
  }));
}

function newId(list: SnippetEntry[]): string {
  let id = "";
  do id = `s${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
  while (list.some((s) => s.id === id));
  return id;
}

export function SnippetsPage() {
  const { l10n } = useLocalization();
  const methodId = useId();
  return (
    <ModulePage id="snippets">
      {(ctx) => {
        const pickerOff = !bool(ctx.settings.picker, true);
        const list = snippetList(ctx.settings);
        const save = (next: SnippetEntry[]) => ctx.update({ snippets: next });
        const change = (i: number, patch: Partial<SnippetEntry>) =>
          save(list.map((s, j) => (j === i ? { ...s, ...patch } : s)));
        const move = (i: number, d: number) => {
          const j = i + d;
          const a = list[i];
          const b = list[j];
          if (!a || !b) return;
          const next = [...list];
          next[i] = b;
          next[j] = a;
          save(next);
        };
        return (
          <>
            <Group title={l10n.getString("sn-group-picker")}>
              <SwitchRow
                label={l10n.getString("sn-picker")}
                hint={l10n.getString("sn-picker-hint")}
                checked={!pickerOff}
                onChange={(v) => ctx.update({ picker: v })}
              />
              <HotkeyRow
                ctx={ctx}
                field="hotkey"
                label={l10n.getString("hotkey-label")}
                hint={l10n.getString("hotkey-hint")}
                disabled={pickerOff}
              />
              <Row label={l10n.getString("sn-insert-method")} hint={l10n.getString("sn-insert-method-hint")} htmlFor={methodId}>
                <Select
                  id={methodId}
                  value={str(ctx.settings.insert_method, "auto")}
                  options={[
                    { value: "auto", label: l10n.getString("sn-method-auto") },
                    { value: "type", label: l10n.getString("sn-method-type") },
                    { value: "paste", label: l10n.getString("sn-method-paste") },
                  ]}
                  onChange={(v) => ctx.update({ insert_method: v })}
                />
              </Row>
            </Group>

            <Group title={l10n.getString("sn-group-list")}>
              <div className="row">
                <span className="row-hint">
                  {l10n.getString("sn-placeholders")} <code dir="ltr">{"{date}"}</code>{" "}
                  {l10n.getString("sn-placeholder-date")} · <code dir="ltr">{"{time}"}</code>{" "}
                  {l10n.getString("sn-placeholder-time")}
                </span>
              </div>
              {list.length === 0 && (
                <div className="row">
                  <span className="row-hint">{l10n.getString("sn-empty")}</span>
                </div>
              )}
              {list.map((s, i) => (
                <SnippetRow
                  key={s.id}
                  ctx={ctx}
                  snippet={s}
                  first={i === 0}
                  last={i === list.length - 1}
                  onChange={(patch) => change(i, patch)}
                  onMove={(d) => move(i, d)}
                  onRemove={() => save(list.filter((_, j) => j !== i))}
                />
              ))}
              <div className="row">
                <Button
                  onClick={() =>
                    save([...list, { id: newId(list), name: "", text: "", hotkey: "", enabled: true }])
                  }
                >
                  {l10n.getString("sn-add")}
                </Button>
              </div>
            </Group>
          </>
        );
      }}
    </ModulePage>
  );
}

function SnippetRow(props: {
  ctx: ModuleCtx;
  snippet: SnippetEntry;
  first: boolean;
  last: boolean;
  onChange: (patch: Partial<SnippetEntry>) => void;
  onMove: (d: number) => void;
  onRemove: () => void;
}) {
  const { l10n } = useLocalization();
  const nameId = useId();
  const textId = useId();
  const hintId = useId();
  const s = props.snippet;
  const title = s.name.trim() || s.text.split(/\r?\n/).find((l) => l.trim())?.trim() || l10n.getString("sn-untitled");
  const off = !s.enabled;
  const module: ModuleId = props.ctx.module.id;
  return (
    <div className="row sn-row" data-stacked="true">
      <div className="sn-head">
        <span className="row-label sn-title">
          <bdi>{title}</bdi>
        </span>
        <div className="row-control">
          <button
            type="button"
            className="icon-btn"
            disabled={props.first}
            aria-label={l10n.getString("sn-move-up", { name: title })}
            onClick={() => props.onMove(-1)}
          >
            <ArrowIcon up />
          </button>
          <button
            type="button"
            className="icon-btn"
            disabled={props.last}
            aria-label={l10n.getString("sn-move-down", { name: title })}
            onClick={() => props.onMove(1)}
          >
            <ArrowIcon up={false} />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={l10n.getString("sn-remove", { name: title })}
            title={l10n.getString("sn-remove", { name: title })}
            onClick={props.onRemove}
          >
            <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} aria-hidden focusable={false}>
              <path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-12M9 7V4h6v3" />
            </svg>
          </button>
          <Switch
            label={l10n.getString("sn-toggle", { name: title })}
            checked={s.enabled}
            onChange={(enabled) => props.onChange({ enabled })}
          />
        </div>
      </div>
      <label className="row-hint" htmlFor={nameId}>
        {l10n.getString("sn-name")}
      </label>
      <input
        id={nameId}
        className="select cp-input"
        value={s.name}
        disabled={off}
        placeholder={l10n.getString("sn-name-placeholder")}
        onChange={(e) => props.onChange({ name: e.target.value })}
      />
      <label className="row-hint" htmlFor={textId}>
        {l10n.getString("sn-text")}
      </label>
      <textarea
        id={textId}
        className="textarea sn-text"
        dir="auto"
        rows={3}
        value={s.text}
        disabled={off}
        onChange={(e) => props.onChange({ text: e.target.value })}
      />
      {!s.text && (
        <span className="row-hint">
          {l10n.getString("sn-text-empty")}
        </span>
      )}
      <div className="sn-hotkey">
        <span className="row-hint" id={hintId}>
          {l10n.getString("sn-hotkey")}
        </span>
        <HotkeyRecorder
          module={module}
          field={`snippet:${s.id}`}
          value={s.hotkey}
          defaultValue=""
          onChange={(hotkey) => props.onChange({ hotkey })}
          disabled={props.ctx.disabled || off}
          hintId={hintId}
          emptyLabel={l10n.getString("sn-hotkey-none")}
          resetLabel={l10n.getString("sn-hotkey-clear")}
        />
      </div>
    </div>
  );
}
