// Timers & Pomodoro ("المؤقتات"): a small always-on-top window with a
// countdown (presets or a typed duration), a stopwatch and a Pomodoro
// cycle. The clock runs in Rust (samtix-utilities-core::timer) so it keeps
// time while the page is busy; this page only shows snapshots and sends
// commands. Compact mode shrinks it to the clock alone and can let clicks
// pass through; the tool's hotkey brings the clicks back.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { useEffect, useState, type FormEvent, type MouseEvent } from "react";
import type { Lang } from "../../api";
import { utilApi, type Mode, type Snapshot, type TimerCommand, type TmStartup, type WindowMode } from "../api";
import { digits, useDocument } from "../shared";

export function TimersApp({ startup }: { startup: TmStartup }) {
  const { lang, l10n } = useDocument(startup, "tm-window-title");
  return (
    <LocalizationProvider l10n={l10n}>
      <Timers startup={startup} lang={lang} />
    </LocalizationProvider>
  );
}

function presetsOf(v: unknown): number[] {
  const list = Array.isArray(v) ? v.filter((n): n is number => typeof n === "number" && n > 0 && n <= 1440) : [];
  return list.length ? list.slice(0, 8) : [1, 5, 10, 15, 25, 45];
}

/** Arabic-Indic digits when the setting says so, or "auto" in Arabic. */
function useClockDigits(setting: unknown, lang: Lang): (s: string) => string {
  const arabic = setting === "arabic" || (setting !== "latin" && lang === "ar");
  return (s) => (arabic ? digits(s, "ar") : s);
}

function Timers({ startup, lang }: { startup: TmStartup; lang: Lang }) {
  const { l10n } = useLocalization();
  const [snap, setSnap] = useState<Snapshot>(startup.snapshot);
  const [mode, setMode] = useState<WindowMode>({ compact: startup.compact, click_through: startup.click_through });
  const [tab, setTab] = useState<Mode>(startup.snapshot.mode);
  const [custom, setCustom] = useState("");
  const [invalid, setInvalid] = useState(false);
  const presets = presetsOf(startup.settings.presets);
  const allowClickThrough = startup.settings.click_through === true;
  const clock = useClockDigits(startup.settings.digits, lang);
  const num = (n: number) => clock(String(n));

  useEffect(() => {
    const offs = [utilApi.onTmState(setSnap), utilApi.onTmMode(setMode)];
    return () => offs.forEach((o) => o.then((f) => f()).catch(() => {}));
  }, []);

  const send = (cmd: TimerCommand) =>
    utilApi
      .tmCommand(cmd)
      .then(setSnap)
      .catch(() => {});

  const compact = (on: boolean) =>
    utilApi
      .tmSetCompact(on)
      .then(setMode)
      .catch(() => {});

  const clickThrough = (on: boolean) =>
    utilApi
      .tmSetClickThrough(on)
      .then(setMode)
      .catch(() => {});

  const submitCustom = async (e: FormEvent) => {
    e.preventDefault();
    const ms = await utilApi.tmParse(custom).catch(() => null);
    if (ms === null) {
      setInvalid(true);
      return;
    }
    setInvalid(false);
    setCustom("");
    send({ kind: "countdown", ms });
  };

  // Drag from any empty spot (buttons and inputs keep their clicks).
  const drag = (e: MouseEvent) => {
    if (e.button !== 0) return;
    if ((e.target as HTMLElement).closest("button, input, a, label")) return;
    utilApi.startDragging().catch(() => {});
  };

  const phaseLabel =
    snap.mode === "pomodoro"
      ? l10n.getString(`tm-phase-${snap.phase}`)
      : snap.mode === "stopwatch"
        ? l10n.getString("tm-tab-stopwatch")
        : l10n.getString("tm-tab-countdown");
  const progress = Math.min(1, Math.max(0, snap.progress));
  const toggleLabel = l10n.getString(snap.running ? "tm-pause" : snap.finished ? "tm-restart" : "tm-start");

  if (mode.compact) {
    return (
      <div className="tm-app tm-compact" data-running={snap.running} data-finished={snap.finished} onMouseDown={drag}>
        <div className="tm-compact-clock" dir="ltr" aria-live="off">
          {clock(snap.display)}
        </div>
        <span className="tm-compact-phase">{phaseLabel}</span>
        <div className="tm-compact-actions">
          <button type="button" className="tm-icon" onClick={() => send({ kind: "toggle" })} aria-label={toggleLabel} title={toggleLabel}>
            {snap.running ? <PauseGlyph /> : <PlayGlyph />}
          </button>
          {allowClickThrough && (
            <button
              type="button"
              className="tm-icon"
              aria-pressed={mode.click_through}
              onClick={() => clickThrough(!mode.click_through)}
              aria-label={l10n.getString("tm-click-through")}
              title={l10n.getString("tm-click-through-hint")}
            >
              <GhostGlyph />
            </button>
          )}
          <button
            type="button"
            className="tm-icon"
            onClick={() => compact(false)}
            aria-label={l10n.getString("tm-expand")}
            title={l10n.getString("tm-expand")}
          >
            <ExpandGlyph />
          </button>
        </div>
        <span className="tm-compact-bar" style={{ inlineSize: `${progress * 100}%` }} aria-hidden />
      </div>
    );
  }

  return (
    <div className="tm-app" data-running={snap.running} data-finished={snap.finished} onMouseDown={drag}>
      <header className="tm-bar">
        <div className="tm-tabs" role="tablist" aria-label={l10n.getString("tm-window-title")}>
          {(["countdown", "stopwatch", "pomodoro"] as Mode[]).map((m) => (
            <button
              key={m}
              type="button"
              role="tab"
              aria-selected={tab === m}
              className="tm-tab"
              onClick={() => {
                setTab(m);
                if (m === "stopwatch" && snap.mode !== "stopwatch") send({ kind: "stopwatch" });
                if (m === "pomodoro" && snap.mode !== "pomodoro") send({ kind: "pomodoro" });
              }}
            >
              {l10n.getString(`tm-tab-${m}`)}
            </button>
          ))}
        </div>
        <button
          type="button"
          className="tm-icon"
          onClick={() => compact(true)}
          aria-label={l10n.getString("tm-compact")}
          title={l10n.getString("tm-compact")}
        >
          <CompactGlyph />
        </button>
        <button
          type="button"
          className="tm-icon"
          onClick={() => utilApi.close().catch(() => {})}
          aria-label={l10n.getString("tm-close")}
          title={l10n.getString("tm-close-hint")}
        >
          ×
        </button>
      </header>

      <div className="tm-face">
        <span className="tm-phase">
          {phaseLabel}
          {snap.mode === "pomodoro" &&
            ` · ${l10n.getString("tm-cycle", { done: num(snap.completed_work % snap.cycles), total: num(snap.cycles) })}`}
        </span>
        <output className="tm-clock" dir="ltr">
          {clock(snap.display)}
        </output>
        <span className="tm-progress" aria-hidden>
          <span style={{ inlineSize: `${progress * 100}%` }} />
        </span>
      </div>

      {tab === "countdown" && (
        <div className="tm-presets">
          {presets.map((m) => (
            <button key={m} type="button" className="tm-chip" onClick={() => send({ kind: "countdown", ms: m * 60000 })}>
              {l10n.getString("tm-minutes-short", { n: num(m) })}
            </button>
          ))}
          <form className="tm-custom" onSubmit={submitCustom}>
            <input
              className="tm-custom-input"
              dir="ltr"
              value={custom}
              aria-invalid={invalid}
              placeholder={l10n.getString("tm-custom-placeholder")}
              aria-label={l10n.getString("tm-custom-label")}
              title={l10n.getString("tm-custom-hint")}
              onChange={(e) => {
                setCustom(e.target.value);
                setInvalid(false);
              }}
            />
          </form>
        </div>
      )}

      <div className="tm-controls">
        {(tab === snap.mode || tab === "countdown") && (
          <button type="button" className="btn btn-primary" onClick={() => send({ kind: "toggle" })} disabled={tab === "countdown" && snap.mode !== "countdown"}>
            {toggleLabel}
          </button>
        )}
        <button type="button" className="btn btn-secondary" onClick={() => send({ kind: "reset" })}>
          {l10n.getString("tm-reset")}
        </button>
        {snap.mode === "countdown" && tab === "countdown" && (
          <button type="button" className="btn btn-ghost" onClick={() => send({ kind: "add", ms: 60000 })}>
            {l10n.getString("tm-add-minute", { n: num(1) })}
          </button>
        )}
        {snap.mode === "pomodoro" && tab === "pomodoro" && (
          <button type="button" className="btn btn-ghost" onClick={() => send({ kind: "skip" })}>
            {l10n.getString("tm-skip")}
          </button>
        )}
      </div>
    </div>
  );
}

// Small glyphs (stroke uses currentColor so they follow the theme).
const G = ({ d }: { d: string }) => (
  <svg width="14" height="14" viewBox="0 0 16 16" fill="none" stroke="currentColor" strokeWidth="1.6" strokeLinecap="round" strokeLinejoin="round" aria-hidden>
    <path d={d} />
  </svg>
);
const PlayGlyph = () => <G d="M5 3.5v9l7-4.5z" />;
const PauseGlyph = () => <G d="M5.5 3.5v9M10.5 3.5v9" />;
const CompactGlyph = () => <G d="M3 10h10M9 6l4 4-4 4" />;
const ExpandGlyph = () => <G d="M3 3h4M3 3v4M13 13H9M13 13V9" />;
const GhostGlyph = () => <G d="M4 13V7a4 4 0 0 1 8 0v6l-2-1.5L8 13l-2-1.5zM6.5 7h.01M9.5 7h.01" />;
