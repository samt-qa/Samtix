// Clipboard tool page. Setting keys match
// `samtix_clipboard_core::config::default_settings()`. History, paste stack
// and sync each have their own switch; pairing runs in this app (see
// `src-tauri/src/clipboard.rs`).

import { useLocalization } from "@fluent/react";
import { useCallback, useEffect, useId, useState } from "react";
import { api, type PairState, type SyncDevices } from "../api";
import { Button, Group, NumberInput, Row, Segmented, Slider, SwitchRow } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { useStore } from "../store";
import { ModulePage, type ModuleCtx } from "./ModulePage";

const num = (v: unknown, fallback: number) => (typeof v === "number" ? v : fallback);
const bool = (v: unknown) => v === true;
const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

export function ClipboardPage() {
  return (
    <ModulePage id="clipboard">
      {(ctx) => (
        <>
          <HistoryGroup ctx={ctx} />
          <PrivacyGroup ctx={ctx} />
          <StackGroup ctx={ctx} />
          <SyncGroup ctx={ctx} />
        </>
      )}
    </ModulePage>
  );
}

/** A shortcut row for one of the tool's two hotkeys. */
function HotkeyRow(props: { ctx: ModuleCtx; field: "hotkey" | "stack_hotkey"; label: string; disabled: boolean }) {
  const { ctx, field } = props;
  const hintId = useId();
  const { l10n } = useLocalization();
  return (
    <div className="row" data-disabled={props.disabled}>
      <div className="row-text">
        <span className="row-label">{props.label}</span>
        <span className="row-hint" id={hintId}>
          {l10n.getString("hotkey-hint")}
        </span>
      </div>
      <div className="row-control">
        <HotkeyRecorder
          module="clipboard"
          value={str(ctx.settings[field], str(ctx.module.defaults[field], ""))}
          defaultValue={str(ctx.module.defaults[field], "")}
          onChange={(hotkey) => ctx.update({ [field]: hotkey })}
          disabled={ctx.disabled || props.disabled}
          hintId={hintId}
        />
      </div>
    </div>
  );
}

function HistoryGroup({ ctx }: { ctx: ModuleCtx }) {
  const { l10n } = useLocalization();
  const maxId = useId();
  const daysId = useId();
  const imgId = useId();
  const off = !bool(ctx.settings.history_enabled);
  const keepDays = num(ctx.settings.keep_days, 30);
  const imageMb = num(ctx.settings.max_image_mb, 8);
  return (
    <Group title={l10n.getString("cb-group-history")}>
      <SwitchRow
        label={l10n.getString("cb-history-enabled")}
        hint={l10n.getString("cb-history-enabled-hint")}
        checked={!off}
        onChange={(v) => ctx.update({ history_enabled: v })}
      />
      <HotkeyRow ctx={ctx} field="hotkey" label={l10n.getString("cb-popup-hotkey")} disabled={off} />
      <Row label={l10n.getString("cb-max-items")} htmlFor={maxId} disabled={off}>
        <NumberInput
          id={maxId}
          min={1}
          max={500}
          value={num(ctx.settings.max_items, 50)}
          disabled={off}
          onChange={(v) => ctx.update({ max_items: v })}
        />
      </Row>
      <Row label={l10n.getString("cb-keep-days")} hint={l10n.getString("cb-keep-days-hint")} htmlFor={daysId} disabled={off}>
        <NumberInput
          id={daysId}
          min={0}
          max={365}
          value={keepDays}
          disabled={off}
          onChange={(v) => ctx.update({ keep_days: v })}
        />
      </Row>
      <SwitchRow
        label={l10n.getString("cb-persist")}
        hint={l10n.getString("cb-persist-hint")}
        checked={bool(ctx.settings.persist)}
        disabled={off}
        onChange={(v) => ctx.update({ persist: v })}
      />
      <SwitchRow
        label={l10n.getString("cb-store-rich")}
        checked={bool(ctx.settings.store_rich_text)}
        disabled={off}
        onChange={(v) => ctx.update({ store_rich_text: v })}
      />
      <SwitchRow
        label={l10n.getString("cb-store-images")}
        checked={bool(ctx.settings.store_images)}
        disabled={off}
        onChange={(v) => ctx.update({ store_images: v })}
      />
      <Row label={l10n.getString("cb-max-image")} htmlFor={imgId} disabled={off || !bool(ctx.settings.store_images)}>
        <Slider
          id={imgId}
          min={1}
          max={32}
          value={imageMb}
          disabled={off || !bool(ctx.settings.store_images)}
          display={l10n.getString("unit-mb", { value: imageMb })}
          onChange={(v) => ctx.update({ max_image_mb: v })}
        />
      </Row>
      <SwitchRow
        label={l10n.getString("cb-store-files")}
        hint={l10n.getString("cb-store-files-hint")}
        checked={bool(ctx.settings.store_files)}
        disabled={off}
        onChange={(v) => ctx.update({ store_files: v })}
      />
    </Group>
  );
}

function PrivacyGroup({ ctx }: { ctx: ModuleCtx }) {
  const { l10n } = useLocalization();
  const exclId = useId();
  return (
    <Group title={l10n.getString("cb-group-privacy")}>
      <Row label={l10n.getString("cb-excluded")} hint={l10n.getString("cb-excluded-hint")} htmlFor={exclId} stacked>
        <ExclusionList
          id={exclId}
          value={Array.isArray(ctx.settings.excluded_apps) ? (ctx.settings.excluded_apps as string[]) : []}
          onChange={(apps) => ctx.update({ excluded_apps: apps })}
        />
      </Row>
    </Group>
  );
}

type Order = "fifo" | "lifo";

function StackGroup({ ctx }: { ctx: ModuleCtx }) {
  const { l10n } = useLocalization();
  const off = !bool(ctx.settings.stack_enabled);
  return (
    <Group title={l10n.getString("cb-group-stack")}>
      <SwitchRow
        label={l10n.getString("cb-stack-enabled")}
        hint={l10n.getString("cb-stack-enabled-hint")}
        checked={!off}
        onChange={(v) => ctx.update({ stack_enabled: v })}
      />
      <HotkeyRow ctx={ctx} field="stack_hotkey" label={l10n.getString("cb-stack-hotkey")} disabled={off} />
      <Row label={l10n.getString("cb-stack-order")} disabled={off} stacked>
        <Segmented<Order>
          label={l10n.getString("cb-stack-order")}
          value={str(ctx.settings.stack_order, "fifo") as Order}
          disabled={off}
          options={[
            { value: "fifo", label: l10n.getString("cb-order-fifo") },
            { value: "lifo", label: l10n.getString("cb-order-lifo") },
          ]}
          onChange={(v) => ctx.update({ stack_order: v })}
        />
      </Row>
    </Group>
  );
}

function SyncGroup({ ctx }: { ctx: ModuleCtx }) {
  const { l10n } = useLocalization();
  const { toast } = useStore();
  const nameId = useId();
  const codeId = useId();
  const on = bool(ctx.settings.sync_enabled);
  const [devices, setDevices] = useState<SyncDevices | null>(null);
  const [pair, setPair] = useState<PairState>({ state: "cancelled" });
  const [code, setCode] = useState("");
  const [joining, setJoining] = useState(false);

  const refresh = useCallback(() => {
    api
      .clipboardDevices()
      .then(setDevices)
      .catch((e) => toast("error", String(e)));
  }, [toast]);

  useEffect(refresh, [refresh]);

  // Follow the shown code until it is used, expires or is cancelled.
  useEffect(() => {
    if (pair.state !== "waiting") return;
    const t = window.setInterval(() => {
      api
        .clipboardPairStatus()
        .then((s) => {
          setPair(s);
          if (s.state === "paired") {
            toast("info", l10n.getString("cb-paired-with", { name: s.name }));
            refresh();
          }
        })
        .catch(() => {});
    }, 1000);
    return () => window.clearInterval(t);
  }, [pair.state, refresh, toast, l10n]);

  // Stop showing a code when the page goes away.
  useEffect(() => () => void api.clipboardPairCancel().catch(() => {}), []);

  const join = () => {
    setJoining(true);
    api
      .clipboardPairJoin(code)
      .then((name) => {
        toast("info", l10n.getString("cb-paired-with", { name }));
        setCode("");
        refresh();
      })
      .catch((e) => toast("error", l10n.getString("cb-pair-failed", { error: String(e) })))
      .finally(() => setJoining(false));
  };

  return (
    <Group title={l10n.getString("cb-group-sync")}>
      <SwitchRow
        label={l10n.getString("cb-sync-enabled")}
        hint={l10n.getString("cb-sync-enabled-hint")}
        checked={on}
        onChange={(v) => ctx.update({ sync_enabled: v })}
      />
      <SwitchRow
        label={l10n.getString("cb-sync-images")}
        checked={bool(ctx.settings.sync_images)}
        disabled={!on}
        onChange={(v) => ctx.update({ sync_images: v })}
      />
      <SwitchRow
        label={l10n.getString("cb-sync-files")}
        hint={l10n.getString("cb-sync-files-hint")}
        checked={bool(ctx.settings.sync_files)}
        disabled={!on}
        onChange={(v) => ctx.update({ sync_files: v })}
      />
      <Row label={l10n.getString("cb-device-name")} hint={l10n.getString("cb-device-name-hint")} htmlFor={nameId}>
        <input
          id={nameId}
          className="number cb-text"
          type="text"
          maxLength={64}
          placeholder={devices?.this_device ?? ""}
          value={str(ctx.settings.device_name, "")}
          onChange={(e) => ctx.update({ device_name: e.target.value })}
        />
      </Row>

      <Row label={l10n.getString("cb-pair-show")} hint={l10n.getString("cb-pair-show-hint")}>
        {pair.state === "waiting" ? (
          <span className="cb-pair">
            <code className="cb-code" dir="ltr" aria-live="polite">
              {pair.code.slice(0, 3)} {pair.code.slice(3)}
            </code>
            <Button
              onClick={() =>
                api
                  .clipboardPairCancel()
                  .then(() => setPair({ state: "cancelled" }))
                  .catch(() => {})
              }
            >
              {l10n.getString("cb-pair-cancel")}
            </Button>
          </span>
        ) : (
          <Button
            onClick={() =>
              api
                .clipboardPairHost()
                .then(setPair)
                .catch((e) => toast("error", l10n.getString("cb-pair-failed", { error: String(e) })))
            }
          >
            {l10n.getString("cb-pair-show-button")}
          </Button>
        )}
      </Row>
      {pair.state === "waiting" && pair.attempts_left < 3 && (
        <Row label="" hint={l10n.getString("cb-pair-attempts", { n: pair.attempts_left })} />
      )}
      {(pair.state === "expired" || pair.state === "failed") && (
        <Row label="" error={l10n.getString(pair.state === "expired" ? "cb-pair-expired" : "cb-pair-burned")} />
      )}

      <Row label={l10n.getString("cb-pair-enter")} hint={l10n.getString("cb-pair-enter-hint")} htmlFor={codeId}>
        <span className="cb-pair">
          <input
            id={codeId}
            className="number cb-code-input"
            type="text"
            inputMode="numeric"
            dir="ltr"
            autoComplete="off"
            maxLength={9}
            placeholder="123 456"
            value={code}
            onChange={(e) => setCode(e.target.value)}
            onKeyDown={(e) => {
              if (e.key === "Enter" && !joining) join();
            }}
          />
          <Button variant="primary" disabled={joining || code.trim() === ""} onClick={join}>
            {l10n.getString(joining ? "cb-pair-joining" : "cb-pair-join")}
          </Button>
        </span>
      </Row>

      <Row label={l10n.getString("cb-devices")} stacked>
        {devices && devices.devices.length > 0 ? (
          <ul className="cb-devices">
            {devices.devices.map((d) => (
              <li key={d.id}>
                <span className="cb-device-name">{d.name}</span>
                <code className="cb-device-id" dir="ltr">
                  {d.id.slice(0, 8)}
                </code>
                <Button
                  variant="ghost"
                  ariaLabel={l10n.getString("cb-unpair-named", { name: d.name })}
                  onClick={() =>
                    api
                      .clipboardUnpair(d.id)
                      .then(refresh)
                      .catch((e) => toast("error", String(e)))
                  }
                >
                  {l10n.getString("cb-unpair")}
                </Button>
              </li>
            ))}
          </ul>
        ) : (
          <span className="row-hint">{l10n.getString("cb-no-devices")}</span>
        )}
      </Row>
      <Row label="" hint={l10n.getString("cb-firewall-note")} />
    </Group>
  );
}

/** One program name per line; saved as a trimmed, de-duplicated list. */
function ExclusionList(props: { id: string; value: string[]; onChange: (v: string[]) => void }) {
  const [text, setText] = useState(props.value.join("\n"));
  const joined = props.value.join("\n");
  useEffect(() => {
    setText((t) => (clean(t).join("\n") === joined ? t : joined));
  }, [joined]);
  return (
    <textarea
      id={props.id}
      className="textarea"
      dir="ltr"
      rows={5}
      spellCheck={false}
      value={text}
      placeholder="KeePassXC.exe"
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
