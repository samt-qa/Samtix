// Home: a dashboard like PowerToys' Home page. Status cards (version and
// what's new, shortcut conflicts, tools on), quick access to the tools'
// actions, every shortcut in one list, and every tool with its switch.

import { useLocalization } from "@fluent/react";
import { useState } from "react";
import { api, type ModuleId } from "../api";
import { ConflictsDialog, shortcutLabel } from "../components/ConflictsDialog";
import { Kbd, Switch } from "../components/Controls";
import {
  AppsIcon,
  BoltIcon,
  CheckCircleIcon,
  ChevronIcon,
  KeyboardIcon,
  ModuleIcon,
  SparkleIcon,
  WarningIcon,
} from "../components/Icons";
import { parts } from "../hotkeys";
import { allShortcuts, conflicts, normHotkey } from "../shortcuts";
import { isEnabled, useStore } from "../store";

/** Quick access buttons: tool + runner action (`rename` opens its window). */
const QUICK: { module: ModuleId; action: string; label?: string }[] = [
  { module: "system_info", action: "open" },
  { module: "system_info", action: "bar", label: "quick-system_info-bar" },
  { module: "color_picker", action: "activate" },
  { module: "screenshot", action: "region" },
  { module: "rename", action: "window" },
  { module: "disk_map", action: "open" },
  { module: "port_inspector", action: "open" },
  { module: "timers", action: "open" },
  { module: "drop_shelf", action: "open" },
  { module: "undo_close", action: "list" },
];

export function HomePage(props: { onNavigate: (m: ModuleId) => void }) {
  const { l10n } = useLocalization();
  const { state, setModuleEnabled, toast } = useStore();
  const [showConflicts, setShowConflicts] = useState(false);
  const t = (id: string, args?: Record<string, string | number>) => l10n.getString(id, args);

  const on = (id: ModuleId) =>
    !!state.modules.find((m) => m.id === id)?.supported && isEnabled(state.general, id);
  const shortcuts = allShortcuts(state);
  const clashKeys = new Set(
    conflicts(state)
      .filter((c) => !c.ignored)
      .map((c) => c.key),
  );
  const open = clashKeys.size;
  const partOn = (q: (typeof QUICK)[number]) => {
    const s = state.modules.find((m) => m.id === q.module)?.settings ?? {};
    if (q.module === "system_info") return (q.action === "bar" ? s.bar_enabled : s.info_enabled) !== false;
    return true;
  };
  const quick = QUICK.filter((q) => on(q.module) && partOn(q));
  const runnerUp = state.runtime.runner_running;
  const supported = state.modules.filter((m) => m.supported);

  const run = (module: ModuleId, action: string) => {
    const done = module === "rename" ? api.openRename().then(() => true) : api.runAction(module, action);
    done
      .then((ok) => {
        if (!ok) toast("error", t("home-runner-needed"));
      })
      .catch((e) => toast("error", t("action-failed", { error: String(e) })));
  };

  return (
    <div className="page home">
      <header className="page-header">
        <h1 className="page-title">{t("home-title")}</h1>
        <p className="page-desc">{t("home-desc")}</p>
      </header>

      <div className="home-cards">
        <button
          type="button"
          className="home-card"
          onClick={() => api.openUrl(`${state.repository_url}/${state.store ? "blob/main/CHANGELOG.md" : "releases"}`).catch(() => {})}
        >
          <span className="home-card-icon">
            <SparkleIcon size={22} />
          </span>
          <span className="home-card-text">
            <span className="home-card-title">{t("home-whats-new")}</span>
            <span className="home-card-sub">{t("home-version", { version: state.version })}</span>
          </span>
          <ChevronIcon />
        </button>
        <button
          type="button"
          className="home-card"
          data-state={open > 0 ? "warn" : "ok"}
          onClick={() => setShowConflicts(true)}
        >
          <span className="home-card-icon">
            {open > 0 ? <WarningIcon size={22} /> : <CheckCircleIcon size={22} />}
          </span>
          <span className="home-card-text">
            <span className="home-card-title">{t("home-conflicts")}</span>
            <span className="home-card-sub">
              {open > 0 ? t("home-conflicts-count", { count: open }) : t("home-conflicts-none")}
            </span>
          </span>
          <ChevronIcon />
        </button>
        <div className="home-card" data-static="true">
          <span className="home-card-icon">
            <AppsIcon size={22} />
          </span>
          <span className="home-card-text">
            <span className="home-card-title">{t("home-tools-on")}</span>
            <span className="home-card-sub">
              {t("home-tools-count", { on: supported.filter((m) => on(m.id)).length, total: supported.length })}
            </span>
          </span>
        </div>
      </div>

      {quick.length > 0 && (
        <section className="group" aria-labelledby="home-quick">
          <h2 id="home-quick" className="group-title group-title-icon">
            <BoltIcon size={16} />
            {t("home-quick")}
          </h2>
          <div className="quick-grid">
            {quick.map((q) => (
              <button
                key={`${q.module}/${q.action}`}
                type="button"
                className="quick-tile"
                disabled={!runnerUp && q.module !== "rename"}
                onClick={() => run(q.module, q.action)}
              >
                <span className="quick-icon">
                  <ModuleIcon id={q.module} size={24} />
                </span>
                <span className="quick-name">{t(q.label ?? `quick-${q.module}`)}</span>
              </button>
            ))}
          </div>
        </section>
      )}

      <div className="home-columns">
        <section className="group" aria-labelledby="home-shortcuts">
          <h2 id="home-shortcuts" className="group-title group-title-icon">
            <KeyboardIcon size={16} />
            {t("home-shortcuts")}
          </h2>
          <div className="group-body home-list">
            {shortcuts.length === 0 && <p className="home-empty">{t("home-shortcuts-none")}</p>}
            {shortcuts.map((s) => (
              <button
                key={`${s.module}/${s.field}`}
                type="button"
                className="home-item"
                onClick={() => props.onNavigate(s.module)}
              >
                <span className="row-icon">
                  <ModuleIcon id={s.module} />
                </span>
                <span className="home-item-text">
                  <span className="home-item-name">{shortcutLabel(s, (id) => t(id))}</span>
                  <span className="home-item-sub">{t(`module-${s.module}`)}</span>
                </span>
                {clashKeys.has(normHotkey(s.hotkey)) && (
                  <span className="home-clash" title={t("home-conflicts")}>
                    <WarningIcon size={16} />
                  </span>
                )}
                <Kbd keys={parts(s.hotkey)} />
              </button>
            ))}
          </div>
        </section>

        <section className="group" aria-labelledby="home-tools">
          <h2 id="home-tools" className="group-title group-title-icon">
            <AppsIcon size={16} />
            {t("home-tools")}
          </h2>
          <div className="group-body home-list">
            {supported.map((m) => {
              const name = t(`module-${m.id}`);
              return (
                <div key={m.id} className="home-item home-tool">
                  <span className="row-icon">
                    <ModuleIcon id={m.id} />
                  </span>
                  <button type="button" className="home-item-text home-link" onClick={() => props.onNavigate(m.id)}>
                    <span className="home-item-name">{name}</span>
                  </button>
                  <Switch
                    label={t("module-enable", { name })}
                    checked={isEnabled(state.general, m.id)}
                    onChange={(v) => setModuleEnabled(m.id, v)}
                  />
                  <button
                    type="button"
                    className="icon-btn"
                    aria-label={t("home-open-tool", { name })}
                    onClick={() => props.onNavigate(m.id)}
                  >
                    <ChevronIcon />
                  </button>
                </div>
              );
            })}
          </div>
        </section>
      </div>

      <ConflictsDialog open={showConflicts} onClose={() => setShowConflicts(false)} onNavigate={props.onNavigate} />
    </div>
  );
}
