// Shortcut recorder: select it, press the keys, done. Follows PowerToys
// `src/settings-ui/Settings.UI/SettingsXAML/Controls/ShortcutControl/`
// (live preview while modifiers are held, Esc cancels, a modifier is
// required, conflicts shown in red) with an extra OS check: the Rust side
// briefly registers the new shortcut to see whether another program owns it.

import { useLocalization } from "@fluent/react";
import { useRef, useState, type KeyboardEvent as ReactKeyboardEvent } from "react";
import { api, type ModuleId } from "../api";
import { parts, recordEvent, sameHotkey, toText, usedHotkeys } from "../hotkeys";
import { isEnabled, useStore } from "../store";
import { Kbd } from "./Controls";
import { ResetIcon } from "./Icons";

export function HotkeyRecorder(props: {
  module: ModuleId;
  /** Settings key the shortcut is saved under (default `hotkey`). */
  field?: string;
  value: string;
  defaultValue: string;
  onChange: (hotkey: string) => void;
  disabled?: boolean;
  hintId: string;
  /** Shown instead of keys while there is no shortcut (optional shortcuts). */
  emptyLabel?: string;
  /** Label of the reset button (default: "Reset to default"). */
  resetLabel?: string;
}) {
  const { l10n } = useLocalization();
  const { state } = useStore();
  const [recording, setRecording] = useState(false);
  const [preview, setPreview] = useState<string[]>([]);
  const [error, setError] = useState<string | null>(null);
  const busy = useRef(false);
  const field = props.field ?? "hotkey";

  // Conflicts with another Samtix shortcut (another tool, or another
  // shortcut of this one), or reported by the runner.
  const other = props.value
    ? state.modules
        .filter((m) => isEnabled(state.general, m.id))
        .flatMap((m) => usedHotkeys(m.id, m.settings))
        .find(
          (u) =>
            !(u.module === props.module && u.field === field) && sameHotkey(u.hotkey, props.value),
        )
    : undefined;
  const runtimeConflict =
    state.runtime.runner?.hotkey_conflicts?.[props.module]?.some((h) => sameHotkey(h, props.value)) ??
    false;
  const conflict = other
    ? other.module === props.module
      ? l10n.getString("hotkey-used-here")
      : l10n.getString("hotkey-used-by", { module: l10n.getString(`module-${other.module}`) })
    : runtimeConflict && isEnabled(state.general, props.module)
      ? l10n.getString("hotkey-runtime-conflict")
      : null;
  const resetLabel = props.resetLabel ?? l10n.getString("hotkey-reset");
  const message = error ?? conflict;

  const stop = () => {
    setRecording(false);
    setPreview([]);
  };

  const onKeyDown = async (e: ReactKeyboardEvent<HTMLButtonElement>) => {
    if (!recording) return;
    const ev = e.nativeEvent;
    const r = recordEvent(ev);
    // Plain Tab still moves focus (and ends recording through blur).
    if (ev.key === "Tab" && r.modifiers.length === 0) return;
    e.preventDefault();
    e.stopPropagation();
    if (ev.repeat || busy.current) return;
    if (ev.key === "Escape" && r.modifiers.length === 0) {
      stop();
      return;
    }
    if (r.key === undefined) {
      setPreview(r.modifiers);
      return;
    }
    if (r.key === null) {
      setError(l10n.getString("hotkey-bad-key"));
      return;
    }
    if (r.modifiers.length === 0) {
      setError(l10n.getString("hotkey-need-modifier"));
      setPreview([r.key]);
      return;
    }
    const text = toText(r);
    setPreview(parts(text));
    if (sameHotkey(text, props.value)) {
      setError(null);
      stop();
      return;
    }
    busy.current = true;
    try {
      const res = await api.checkHotkey(text);
      if (res.status === "invalid") {
        setError(l10n.getString("hotkey-bad-key"));
      } else if (res.status === "taken") {
        setError(l10n.getString("hotkey-taken"));
      } else {
        setError(null);
        props.onChange(res.hotkey);
        stop();
      }
    } finally {
      busy.current = false;
    }
  };

  const shown = recording && preview.length > 0 ? preview : parts(props.value);

  return (
    <div className="hotkey">
      <div className="hotkey-line">
        <button
          type="button"
          className="hotkey-box"
          data-recording={recording}
          data-conflict={!!message && !recording}
          disabled={props.disabled}
          aria-describedby={props.hintId}
          aria-label={l10n.getString("hotkey-edit", { hotkey: props.value })}
          onClick={() => {
            setError(null);
            setRecording(true);
            setPreview([]);
          }}
          onKeyDown={onKeyDown}
          onBlur={stop}
        >
          {recording && preview.length === 0 ? (
            <span className="hotkey-prompt">{l10n.getString("hotkey-recording")}</span>
          ) : shown.length === 0 && props.emptyLabel ? (
            <span className="hotkey-prompt">{props.emptyLabel}</span>
          ) : (
            <Kbd keys={shown} />
          )}
        </button>
        {!sameHotkey(props.value, props.defaultValue) && (
          <button
            type="button"
            className="icon-btn"
            disabled={props.disabled}
            title={resetLabel}
            aria-label={resetLabel}
            onClick={() => {
              setError(null);
              props.onChange(props.defaultValue);
            }}
          >
            <ResetIcon />
          </button>
        )}
      </div>
      {message && (
        <span className="row-error" role="alert">
          {message}
        </span>
      )}
    </div>
  );
}
