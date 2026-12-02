// Shortcut conflicts window, after PowerToys' "Shortcut conflicts" dialog:
// one card per clashing key combination, the shortcuts that use it (each
// with a recorder to change it, or a link to its page), and "Ignore
// conflict", saved in `GeneralSettings.ignored_conflicts`.

import { useLocalization } from "@fluent/react";
import { useEffect, useId, useRef } from "react";
import type { ModuleId } from "../api";
import { parts } from "../hotkeys";
import { conflicts, simpleField, type Shortcut } from "../shortcuts";
import { useStore } from "../store";
import { Button, Kbd } from "./Controls";
import { HotkeyRecorder } from "./HotkeyRecorder";
import { ChevronIcon, CloseIcon, ModuleIcon } from "./Icons";

export function shortcutLabel(s: Shortcut, t: (id: string) => string): string {
  if (s.labelId) return t(s.labelId);
  return s.name || t(`module-${s.module}`);
}

export function ConflictsDialog(props: { open: boolean; onClose: () => void; onNavigate: (m: ModuleId) => void }) {
  const { l10n } = useLocalization();
  const { state, updateGeneral, updateModule } = useStore();
  const ref = useRef<HTMLDialogElement>(null);
  const titleId = useId();
  const t = (id: string) => l10n.getString(id);

  useEffect(() => {
    const d = ref.current;
    if (!d) return;
    if (props.open && !d.open) d.showModal();
    if (!props.open && d.open) d.close();
  }, [props.open]);

  const list = conflicts(state);
  const setIgnored = (key: string, on: boolean) => {
    const now = new Set(state.general.ignored_conflicts ?? []);
    if (on) now.add(key);
    else now.delete(key);
    updateGeneral({ ignored_conflicts: [...now] });
  };

  return (
    <dialog ref={ref} className="dialog conflicts" aria-labelledby={titleId} onClose={props.onClose}>
      <header className="dialog-header">
        <div>
          <h2 id={titleId} className="dialog-title">
            {t("conflicts-title")}
          </h2>
          <p className="dialog-desc">{t("conflicts-desc")}</p>
        </div>
        <button type="button" className="icon-btn" aria-label={t("dialog-close")} onClick={props.onClose}>
          <CloseIcon />
        </button>
      </header>
      <div className="dialog-body">
        {list.length === 0 && <p className="conflicts-none">{t("conflicts-none")}</p>}
        {list.map((c) => (
          <section key={c.key} className="conflict" data-ignored={c.ignored}>
            <div className="conflict-head">
              <Kbd keys={parts(c.hotkey)} />
              <span className="conflict-kind">{t(c.external ? "conflicts-external" : "conflicts-internal")}</span>
              <label className="check">
                <input type="checkbox" checked={c.ignored} onChange={(e) => setIgnored(c.key, e.target.checked)} />
                <span>{t("conflicts-ignore")}</span>
              </label>
            </div>
            <div className="conflict-rows">
              {c.shortcuts.map((s) => {
                const m = state.modules.find((x) => x.id === s.module);
                const hintId = `conflict-${s.module}-${s.field}`;
                return (
                  <div key={`${s.module}/${s.field}`} className="conflict-row">
                    <span className="row-icon">
                      <ModuleIcon id={s.module} />
                    </span>
                    <div className="row-text">
                      <span className="row-label">{t(`module-${s.module}`)}</span>
                      <span className="row-hint" id={hintId}>
                        {shortcutLabel(s, t)}
                      </span>
                    </div>
                    {m && simpleField(s) ? (
                      <HotkeyRecorder
                        module={s.module}
                        field={s.field}
                        value={s.hotkey}
                        defaultValue={String(m.defaults[s.field] ?? "")}
                        hintId={hintId}
                        onChange={(hotkey) => updateModule(s.module, { [s.field]: hotkey })}
                      />
                    ) : (
                      <Button
                        variant="ghost"
                        onClick={() => {
                          props.onClose();
                          props.onNavigate(s.module);
                        }}
                      >
                        {t("conflicts-open-page")}
                        <ChevronIcon />
                      </Button>
                    )}
                  </div>
                );
              })}
            </div>
          </section>
        ))}
      </div>
    </dialog>
  );
}
