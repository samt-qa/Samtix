// Basic controls. Layout uses logical CSS properties only, so every control
// mirrors correctly in RTL without per-direction code.

import { useId, type ReactNode } from "react";

export function Switch(props: {
  checked: boolean;
  onChange: (v: boolean) => void;
  label: string;
  disabled?: boolean;
  id?: string;
}) {
  return (
    <button
      type="button"
      role="switch"
      id={props.id}
      className="switch"
      aria-checked={props.checked}
      aria-label={props.label}
      disabled={props.disabled}
      onClick={() => props.onChange(!props.checked)}
    >
      <span className="switch-thumb" />
    </button>
  );
}

export function Segmented<T extends string>(props: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  label: string;
  disabled?: boolean;
}) {
  const name = useId();
  return (
    <div className="segmented" role="radiogroup" aria-label={props.label}>
      {props.options.map((o) => (
        <label key={o.value} className="segment" data-checked={o.value === props.value}>
          <input
            type="radio"
            name={name}
            value={o.value}
            checked={o.value === props.value}
            disabled={props.disabled}
            onChange={() => props.onChange(o.value)}
          />
          <span>{o.label}</span>
        </label>
      ))}
    </div>
  );
}

export function Select<T extends string>(props: {
  value: T;
  options: { value: T; label: string }[];
  onChange: (v: T) => void;
  id: string;
  disabled?: boolean;
}) {
  return (
    <select
      id={props.id}
      className="select"
      value={props.value}
      disabled={props.disabled}
      onChange={(e) => props.onChange(e.target.value as T)}
    >
      {props.options.map((o) => (
        <option key={o.value} value={o.value}>
          {o.label}
        </option>
      ))}
    </select>
  );
}

export function Slider(props: {
  id: string;
  value: number;
  min: number;
  max: number;
  step?: number;
  onChange: (v: number) => void;
  display: string;
  disabled?: boolean;
}) {
  return (
    <div className="slider">
      <input
        id={props.id}
        type="range"
        min={props.min}
        max={props.max}
        step={props.step ?? 1}
        value={props.value}
        disabled={props.disabled}
        aria-valuetext={props.display}
        onChange={(e) => props.onChange(Number(e.target.value))}
      />
      <output htmlFor={props.id} className="slider-value">
        {props.display}
      </output>
    </div>
  );
}

export function NumberInput(props: {
  id: string;
  value: number;
  min: number;
  max: number;
  onChange: (v: number) => void;
  disabled?: boolean;
}) {
  return (
    <input
      id={props.id}
      className="number"
      type="number"
      inputMode="numeric"
      dir="ltr"
      min={props.min}
      max={props.max}
      value={props.value}
      disabled={props.disabled}
      onChange={(e) => {
        const n = Math.round(Number(e.target.value));
        if (e.target.value !== "" && Number.isFinite(n)) {
          props.onChange(Math.min(props.max, Math.max(props.min, n)));
        }
      }}
    />
  );
}

export function Button(props: {
  children: ReactNode;
  onClick: () => void;
  variant?: "primary" | "secondary" | "ghost";
  disabled?: boolean;
  title?: string;
  ariaLabel?: string;
}) {
  return (
    <button
      type="button"
      className={`btn btn-${props.variant ?? "secondary"}`}
      onClick={props.onClick}
      disabled={props.disabled}
      title={props.title}
      aria-label={props.ariaLabel}
    >
      {props.children}
    </button>
  );
}

/** A titled card of settings rows. */
export function Group(props: { title: string; children: ReactNode }) {
  const id = useId();
  return (
    <section className="group" aria-labelledby={id}>
      <h2 id={id} className="group-title">
        {props.title}
      </h2>
      <div className="group-body">{props.children}</div>
    </section>
  );
}

/** One setting: label + hint on the start side, control on the end side. */
export function Row(props: {
  label: string;
  /** Leading icon, like the icons of PowerToys' settings cards. */
  icon?: ReactNode;
  hint?: ReactNode;
  htmlFor?: string;
  children?: ReactNode;
  stacked?: boolean;
  disabled?: boolean;
  error?: string;
}) {
  return (
    <div className="row" data-stacked={props.stacked ?? false} data-disabled={props.disabled ?? false}>
      {props.icon && <span className="row-icon">{props.icon}</span>}
      <div className="row-text">
        {props.htmlFor ? (
          <label className="row-label" htmlFor={props.htmlFor}>
            {props.label}
          </label>
        ) : (
          <span className="row-label">{props.label}</span>
        )}
        {props.hint && <span className="row-hint">{props.hint}</span>}
        {props.error && (
          <span className="row-error" role="alert">
            {props.error}
          </span>
        )}
      </div>
      {props.children && <div className="row-control">{props.children}</div>}
    </div>
  );
}

/** A row whose label is tied to its switch. */
export function SwitchRow(props: {
  label: string;
  icon?: ReactNode;
  hint?: ReactNode;
  checked: boolean;
  onChange: (v: boolean) => void;
  disabled?: boolean;
}) {
  const id = useId();
  return (
    <Row label={props.label} icon={props.icon} hint={props.hint} htmlFor={id} disabled={props.disabled}>
      <Switch
        id={id}
        label={props.label}
        checked={props.checked}
        onChange={props.onChange}
        disabled={props.disabled}
      />
    </Row>
  );
}

export function Kbd({ keys }: { keys: string[] }) {
  return (
    <span className="kbd-group" dir="ltr">
      {keys.map((k) => (
        <kbd key={k} className="kbd">
          {k}
        </kbd>
      ))}
    </span>
  );
}
