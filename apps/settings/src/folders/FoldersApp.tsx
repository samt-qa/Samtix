// Quick Folders window ("Create folders"): a text editor on the start side
// (one folder per line, indentation or "/" for nesting, {1..10} series,
// templates, pasted lists, a copied structure) and a live tree preview on
// the end side (what will be created, what exists, what cannot be created
// and why). Parsing and checks run in Rust (samtix-rename-core `folders`).
// Every helper follows its own switch in the settings window.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { Theme } from "../api";
import { Button, Switch } from "../components/Controls";
import { direction, normalizeLang } from "../i18n";
import {
  foldersApi,
  type FolderPreview,
  type QfPrefs,
  type QfStartup,
  type Snippet,
  type Template,
} from "./api";
import { foldersLocalization } from "./i18n";

const ROW_HEIGHT = 30;
const PREVIEW_DELAY_MS = 150;

const SNIPPETS: Snippet[] = [
  "numbers",
  "month_numbers",
  "month_names",
  "day_numbers",
  "weekdays",
  "years",
  "today",
];

const HELP: { token: string; id: string }[] = [
  { token: "فصل {1..10}", id: "qf-help-numbers" },
  { token: "{01..12}", id: "qf-help-padding" },
  { token: "{0..100..10}", id: "qf-help-step" },
  { token: "{a..e}  {ا..ي}", id: "qf-help-letters" },
  { token: "{صور,فيديو,مستندات}", id: "qf-help-list" },
  { token: "{2025,2026}/{01..12}", id: "qf-help-combine" },
  { token: "مشروع/صور/2026", id: "qf-help-path" },
];

function useSystemDark(): boolean {
  const query = "(prefers-color-scheme: dark)";
  const [dark, setDark] = useState(() => window.matchMedia(query).matches);
  useEffect(() => {
    const mq = window.matchMedia(query);
    const on = () => setDark(mq.matches);
    mq.addEventListener("change", on);
    return () => mq.removeEventListener("change", on);
  }, []);
  return dark;
}

export function FoldersApp({ startup }: { startup: QfStartup }) {
  const lang = normalizeLang(startup.language);
  const l10n = foldersLocalization(lang);
  const systemDark = useSystemDark();
  const theme: Theme = startup.theme;
  const resolved = theme === "system" ? (systemDark ? "dark" : "light") : theme;

  useLayoutEffect(() => {
    const root = document.documentElement;
    root.lang = lang;
    root.dir = direction(lang);
    root.dataset.theme = resolved;
  }, [lang, resolved]);

  useEffect(() => {
    foldersApi.setWindowTheme(theme).catch(() => {});
  }, [theme]);

  useEffect(() => {
    foldersApi.setTitle(`${l10n.getString("qf-title")} - ${l10n.getString("app-name")}`).catch(() => {});
  }, [l10n]);

  return (
    <LocalizationProvider l10n={l10n}>
      <Main startup={startup} arabic={lang === "ar"} />
    </LocalizationProvider>
  );
}

type Message = { kind: "info" | "error"; text: string };

function Main({ startup, arabic }: { startup: QfStartup; arabic: boolean }) {
  const { l10n } = useLocalization();
  const t = useCallback(
    (id: string, args?: Record<string, string | number>) => l10n.getString(id, args),
    [l10n],
  );
  const [prefs, setPrefs] = useState<QfPrefs>(startup.prefs);
  const [target, setTarget] = useState(startup.target ?? "");
  const [text, setText] = useState("");
  const [series, setSeries] = useState(true);
  const [openAfter, setOpenAfter] = useState(startup.prefs.open_after);
  const [preview, setPreview] = useState<FolderPreview | null>(null);
  const [busy, setBusy] = useState(false);
  const [canUndo, setCanUndo] = useState(startup.can_undo);
  const [templates, setTemplates] = useState<Template[]>(startup.templates);
  const [chosenSaved, setChosenSaved] = useState<string | null>(null);
  const [naming, setNaming] = useState<string | null>(null);
  const [message, setMessage] = useState<Message | null>(null);
  const editor = useRef<HTMLTextAreaElement>(null);
  const ids = { editor: useId(), hint: useId(), insert: useId(), templates: useId(), name: useId() };
  const useSeries = series && prefs.series;

  // Settings may change in the settings window while this one is open.
  useEffect(() => {
    const refresh = () => foldersApi.prefs().then(setPrefs).catch(() => {});
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);

  // "Create folders here…" again while the window is open: new target.
  useEffect(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    foldersApi
      .onTarget(setTarget)
      .then((f) => {
        if (disposed) f();
        else off = f;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      off?.();
    };
  }, []);

  // Live preview, debounced; answers to older requests are dropped.
  const seq = useRef(0);
  useEffect(() => {
    const mine = ++seq.current;
    const timer = window.setTimeout(() => {
      foldersApi
        .preview(target, text, useSeries)
        .then((p) => {
          if (seq.current === mine) setPreview(p);
        })
        .catch((e) => setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) }));
    }, PREVIEW_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [target, text, useSeries, t]);

  const toCreate = preview?.create ?? 0;
  const canCreate = !busy && target !== "" && preview?.target_ok === true && toCreate > 0 && !preview?.error;

  const create = useCallback(async () => {
    if (!canCreate) return;
    setBusy(true);
    setMessage(null);
    try {
      const r = await foldersApi.create(target, text, useSeries, openAfter);
      setCanUndo(r.can_undo);
      const done = t("qf-done", { count: r.created });
      if (r.failed.length > 0) {
        const first = r.failed[0];
        setMessage({
          kind: "error",
          text: `${done} ${t("qf-failed", { count: r.failed.length, error: `${first.path}: ${first.error}` })}`,
        });
      } else {
        setMessage({ kind: "info", text: done });
      }
      setPreview(await foldersApi.preview(target, text, useSeries));
    } catch (e) {
      setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) });
    } finally {
      setBusy(false);
    }
  }, [canCreate, target, text, useSeries, openAfter, t]);

  const undo = async () => {
    setBusy(true);
    try {
      const r = await foldersApi.undo();
      setCanUndo(r.can_undo);
      const parts = [t("qf-undone", { count: r.removed })];
      if (r.kept > 0) parts.push(t("qf-undo-kept", { count: r.kept }));
      setMessage({ kind: "info", text: parts.join(" ") });
      setPreview(await foldersApi.preview(target, text, useSeries));
    } catch (e) {
      setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) });
    } finally {
      setBusy(false);
    }
  };

  // Ctrl+Enter creates, from anywhere in the window.
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && e.key === "Enter") {
        e.preventDefault();
        create();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [create]);

  /** Put `s` at the cursor (or replace the selection). */
  const insert = (s: string) => {
    const el = editor.current;
    const at = el?.selectionStart ?? text.length;
    const end = el?.selectionEnd ?? at;
    setText(text.slice(0, at) + s + text.slice(end));
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(at + s.length, at + s.length);
    });
  };

  /** Add a block of lines at the end (on its own line). */
  const appendBlock = (block: string) => {
    const sep = text === "" || text.endsWith("\n") ? "" : "\n";
    setText(text + sep + block.replace(/\r\n/g, "\n"));
  };

  const chooseTarget = async () => {
    const p = await foldersApi.pickFolder().catch(() => null);
    if (p) setTarget(p);
  };

  const pasteList = async () => {
    const clip = await foldersApi.clipboardText().catch(() => null);
    if (!clip || !clip.trim()) {
      setMessage({ kind: "info", text: t("qf-paste-empty") });
      return;
    }
    appendBlock(clip);
  };

  const copyStructure = async () => {
    const src = await foldersApi.pickFolder().catch(() => null);
    if (!src) return;
    try {
      const s = await foldersApi.structure(src);
      setText(s.text);
      setMessage({
        kind: "info",
        text: s.truncated ? t("qf-copied-truncated", { count: s.count }) : t("qf-copied", { count: s.count }),
      });
    } catch (e) {
      setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) });
    }
  };

  const pickTemplate = (value: string) => {
    if (value.startsWith("b:")) {
      const b = startup.builtins.find((x) => x.id === value.slice(2));
      if (b) setText(arabic ? b.ar : b.en);
      setChosenSaved(null);
    } else if (value.startsWith("s:")) {
      const s = templates.find((x) => x.name === value.slice(2));
      if (s) setText(s.text);
      setChosenSaved(s ? s.name : null);
    }
  };

  const saveTemplate = async (name: string) => {
    const clean = name.trim();
    if (!clean) return;
    try {
      const list = await foldersApi.saveTemplates([
        ...templates.filter((x) => x.name.toLowerCase() !== clean.toLowerCase()),
        { name: clean, text },
      ]);
      setTemplates(list);
      setChosenSaved(clean);
      setNaming(null);
      setMessage({ kind: "info", text: t("qf-template-saved-msg", { name: clean }) });
    } catch (e) {
      setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) });
    }
  };

  const deleteTemplate = async () => {
    if (!chosenSaved) return;
    try {
      const list = await foldersApi.saveTemplates(templates.filter((x) => x.name !== chosenSaved));
      setTemplates(list);
      setMessage({ kind: "info", text: t("qf-template-deleted-msg", { name: chosenSaved }) });
      setChosenSaved(null);
    } catch (e) {
      setMessage({ kind: "error", text: t("qf-error", { error: String(e) }) });
    }
  };

  const rows = preview?.rows ?? [];

  return (
    <div className="rn-app">
      <header className="rn-header">
        <div className="rn-title">
          <span className="hero-icon" data-on="true">
            <FolderPlusIcon />
          </span>
          <h1>{t("qf-title")}</h1>
        </div>
        <div className="rn-actions">
          <Button onClick={undo} disabled={!canUndo || busy}>
            {t("qf-undo")}
          </Button>
          <Button variant="primary" onClick={create} disabled={!canCreate} title={t("qf-shortcut-hint")}>
            {busy ? t("qf-creating") : t("qf-create")}
            {!busy && toCreate > 0 && (
              <span className="qf-count-chip">
                <bdi dir="ltr">{toCreate}</bdi>
              </span>
            )}
          </Button>
        </div>
      </header>

      <div className="qf-body">
        <section className="qf-side">
          <div className="rn-panel">
            <h2>{t("qf-target")}</h2>
            <div className="qf-target">
              {target ? (
                <bdi className="qf-path" dir="ltr" title={target}>
                  {target}
                </bdi>
              ) : (
                <span className="qf-muted">{t("qf-target-none")}</span>
              )}
              <Button variant="secondary" onClick={chooseTarget}>
                {t("qf-target-choose")}
              </Button>
            </div>
            {target && preview && !preview.target_ok && (
              <p className="rn-error" role="alert">
                {t("qf-target-missing")}
              </p>
            )}
          </div>

          <div className="rn-panel qf-editor-panel">
            <label htmlFor={ids.editor} className="qf-label">
              {t("qf-editor")}
            </label>
            <div className="qf-tools">
              {prefs.series && (
                <select
                  id={ids.insert}
                  className="select qf-select"
                  aria-label={t("qf-insert")}
                  value=""
                  onChange={(e) => {
                    const kind = e.target.value as Snippet;
                    if (kind) foldersApi.snippet(kind, arabic).then(insert).catch(() => {});
                  }}
                >
                  <option value="">{t("qf-insert")}</option>
                  {SNIPPETS.map((s) => (
                    <option key={s} value={s}>
                      {t(`qf-snippet-${s}`)}
                    </option>
                  ))}
                </select>
              )}
              {prefs.templates && (
                <select
                  id={ids.templates}
                  className="select qf-select"
                  aria-label={t("qf-templates")}
                  value=""
                  onChange={(e) => pickTemplate(e.target.value)}
                >
                  <option value="">{t("qf-templates")}</option>
                  <optgroup label={t("qf-template-builtin")}>
                    {startup.builtins.map((b) => (
                      <option key={b.id} value={`b:${b.id}`}>
                        {t(`qf-tpl-${b.id}`)}
                      </option>
                    ))}
                  </optgroup>
                  {templates.length > 0 && (
                    <optgroup label={t("qf-template-saved")}>
                      {templates.map((s) => (
                        <option key={s.name} value={`s:${s.name}`}>
                          {s.name}
                        </option>
                      ))}
                    </optgroup>
                  )}
                </select>
              )}
              {prefs.paste && (
                <Button variant="ghost" onClick={pasteList} title={t("qf-paste-hint")}>
                  {t("qf-paste-list")}
                </Button>
              )}
              {prefs.copy_structure && (
                <Button variant="ghost" onClick={copyStructure} title={t("qf-copy-hint")}>
                  {t("qf-copy-structure")}
                </Button>
              )}
            </div>
            <textarea
              id={ids.editor}
              ref={editor}
              className="rn-input qf-editor"
              dir="auto"
              spellCheck={false}
              autoFocus
              aria-describedby={ids.hint}
              placeholder={t("qf-placeholder")}
              value={text}
              onChange={(e) => setText(e.target.value)}
              onKeyDown={(e) => {
                // Tab indents (nesting) instead of leaving the editor.
                if (e.key === "Tab" && !e.ctrlKey && !e.altKey) {
                  e.preventDefault();
                  if (!e.shiftKey) insert("\t");
                }
              }}
            />
            <p id={ids.hint} className="qf-hint">
              {t("qf-editor-hint")}
            </p>
            {prefs.templates && (
              <div className="qf-template-row">
                {naming === null ? (
                  <>
                    <Button variant="ghost" onClick={() => setNaming(chosenSaved ?? "")} disabled={!text.trim()}>
                      {t("qf-template-save")}
                    </Button>
                    {chosenSaved && (
                      <Button variant="ghost" onClick={deleteTemplate}>
                        {t("qf-template-delete")}
                      </Button>
                    )}
                  </>
                ) : (
                  <form
                    className="qf-name-form"
                    onSubmit={(e) => {
                      e.preventDefault();
                      saveTemplate(naming);
                    }}
                  >
                    <input
                      id={ids.name}
                      className="rn-input"
                      dir="auto"
                      autoFocus
                      aria-label={t("qf-template-name")}
                      placeholder={t("qf-template-name")}
                      value={naming}
                      onChange={(e) => setNaming(e.target.value)}
                    />
                    <button type="submit" className="btn btn-primary" disabled={!naming.trim()}>
                      {t("qf-template-save-confirm")}
                    </button>
                    <Button variant="ghost" onClick={() => setNaming(null)}>
                      {t("qf-template-cancel")}
                    </Button>
                  </form>
                )}
              </div>
            )}
            {prefs.series && (
              <>
                <Toggle label={t("qf-series")} checked={series} onChange={setSeries} />
                <details className="rn-help">
                  <summary>{t("qf-help-title")}</summary>
                  <ul>
                    {HELP.map((h) => (
                      <li key={h.token}>
                        <button type="button" className="rn-token" dir="auto" onClick={() => insert(h.token)}>
                          {h.token}
                        </button>
                        <span>{t(h.id)}</span>
                      </li>
                    ))}
                  </ul>
                </details>
              </>
            )}
          </div>
        </section>

        <section className="rn-preview" aria-label={t("qf-preview")}>
          <div className="rn-toolbar">
            <h2 className="qf-preview-title">{t("qf-preview")}</h2>
            <div className="rn-counts" aria-live="polite">
              <span className="rn-count-rename">{t("qf-count-create", { count: toCreate })}</span>
              <span>{t("qf-count-exists", { count: preview?.exists ?? 0 })}</span>
              {(preview?.invalid ?? 0) > 0 && (
                <span className="rn-count-conflicts">{t("qf-count-invalid", { count: preview?.invalid ?? 0 })}</span>
              )}
            </div>
          </div>
          <div className="rn-table qf-table" role="list">
            {preview?.error ? (
              <p className="rn-empty rn-error" role="alert">
                {t("qf-too-many", { limit: preview.error.limit })}
              </p>
            ) : rows.length === 0 ? (
              <p className="rn-empty">{t("qf-empty-preview")}</p>
            ) : (
              <VirtualRows count={rows.length}>
                {(i) => {
                  const r = rows[i];
                  const reason = r.problem ? t(`qf-problem-${r.problem}`) : null;
                  return (
                    <div className="qf-row" data-status={r.status} title={r.path}>
                      <span className="qf-name" style={{ paddingInlineStart: Math.min(r.depth, 24) * 18 }}>
                        <span className="rn-glyph">
                          <FolderGlyph />
                        </span>
                        <bdi className="rn-text">{r.name}</bdi>
                      </span>
                      {r.status === "exists" && <span className="qf-chip">{t("qf-status-exists")}</span>}
                      {reason && <span className="rn-reason">{reason}</span>}
                    </div>
                  );
                }}
              </VirtualRows>
            )}
          </div>
          <div className="qf-footer">
            <Toggle label={t("qf-open-after")} checked={openAfter} onChange={setOpenAfter} />
            <span className="qf-muted">{t("qf-shortcut-hint")}</span>
          </div>
          {message && (
            <div className="rn-message" data-kind={message.kind} role="status">
              {message.text}
            </div>
          )}
        </section>
      </div>
    </div>
  );
}

function Toggle(props: { label: string; checked: boolean; onChange: (v: boolean) => void }) {
  const id = useId();
  return (
    <div className="rn-toggle">
      <label htmlFor={id}>{props.label}</label>
      <Switch id={id} label={props.label} checked={props.checked} onChange={props.onChange} />
    </div>
  );
}

function VirtualRows(props: { count: number; children: (index: number) => ReactNode }) {
  const ref = useRef<HTMLDivElement>(null);
  const [scrollTop, setScrollTop] = useState(0);
  const [height, setHeight] = useState(480);

  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const measure = () => setHeight(el.clientHeight);
    measure();
    const ro = new ResizeObserver(measure);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  const overscan = 8;
  const first = Math.max(0, Math.floor(scrollTop / ROW_HEIGHT) - overscan);
  const last = Math.min(props.count, Math.ceil((scrollTop + height) / ROW_HEIGHT) + overscan);
  const lines: ReactNode[] = [];
  for (let v = first; v < last; v++) {
    lines.push(
      <div key={v} className="qf-line" role="listitem" style={{ insetBlockStart: v * ROW_HEIGHT }}>
        {props.children(v)}
      </div>,
    );
  }
  return (
    <div ref={ref} className="rn-scroll" onScroll={(e) => setScrollTop(e.currentTarget.scrollTop)}>
      <div className="rn-spacer" style={{ blockSize: props.count * ROW_HEIGHT }}>
        {lines}
      </div>
    </div>
  );
}

function FolderGlyph() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">
      <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z" />
    </svg>
  );
}

function FolderPlusIcon() {
  return (
    <svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">
      <path d="M3 6.5A1.5 1.5 0 0 1 4.5 5H9l2 2.5h8.5A1.5 1.5 0 0 1 21 9v8.5a1.5 1.5 0 0 1-1.5 1.5h-15A1.5 1.5 0 0 1 3 17.5z" />
      <path d="M12 10.5v6M9 13.5h6" />
    </svg>
  );
}
