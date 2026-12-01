// Bulk Rename window: options on the start side, live preview on the end
// side (current name → new name, a checkbox per item, conflicts in red),
// Rename and Undo in the header. Layout follows PowerToys PowerRename
// (`src/modules/powerrename/PowerRenameUILib/MainWindow.xaml`).
//
// The engine runs in Rust (samtix-rename-core). The UI only sends the
// options and the unticked rows, debounced, and draws what comes back. The
// list is virtualized so 10,000+ items stay smooth.
//
// Adding: the Add files / Add folder dialogs, drag and drop anywhere on the
// window, Ctrl+V or the Paste button (files copied in File Explorer). Folder
// trees can be folded per folder. Drag and drop and paste each follow their
// own switch in the settings window.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import {
  useCallback,
  useEffect,
  useId,
  useLayoutEffect,
  useMemo,
  useRef,
  useState,
  type ReactNode,
} from "react";
import type { Theme } from "../api";
import { Button, Segmented, Select, Switch } from "../components/Controls";
import { RenameIcon } from "../components/Icons";
import { direction, normalizeLang } from "../i18n";
import {
  DEFAULT_OPTIONS,
  renameApi,
  type AddResult,
  type ApplyTo,
  type ArabicOptions,
  type Digits,
  type ItemRow,
  type Options,
  type PreviewResult,
  type Prefs,
  type PreviewRow,
  type RunResult,
  type Startup,
  type TextCase,
} from "./api";
import { renameLocalization } from "./i18n";

const ROW_HEIGHT = 34;
const PREVIEW_DELAY_MS = 120;
const REMEMBER_DELAY_MS = 800;
/** Levels offered in the "Subfolder levels" list (0 = all). */
const LEVEL_CHOICES = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10];

/** Stable key of a listed item (folding survives re-listing). */
const keyOf = (it: ItemRow) => `${it.parent}\\${it.name}`;

/**
 * For each item, the index just past its subtree. Items come in tree order
 * (a folder, then everything inside it, deeper items with a larger depth).
 */
function subtreeEnds(items: ItemRow[]): Int32Array {
  const end = new Int32Array(items.length);
  const stack: number[] = [];
  for (let i = 0; i < items.length; i++) {
    while (stack.length > 0 && items[stack[stack.length - 1]].depth >= items[i].depth) {
      end[stack.pop() as number] = i;
    }
    stack.push(i);
  }
  for (const i of stack) end[i] = items.length;
  return end;
}

/** Whether a key press happens in a text field (where Ctrl+V pastes text). */
function inTextField(target: EventTarget | null): boolean {
  const el = target as HTMLElement | null;
  if (!el || !el.tagName) return false;
  const tag = el.tagName.toLowerCase();
  return tag === "input" || tag === "textarea" || tag === "select" || el.isContentEditable;
}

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

/** Saved options may come from an older version: fill in missing fields. */
function withDefaults(o: Partial<Options> | undefined): Options {
  return {
    ...DEFAULT_OPTIONS,
    ...(o ?? {}),
    arabic: { ...DEFAULT_OPTIONS.arabic, ...(o?.arabic ?? {}) },
  };
}

export function RenameApp({ startup }: { startup: Startup }) {
  const lang = normalizeLang(startup.language);
  const l10n = renameLocalization(lang);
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
    renameApi.setWindowTheme(theme).catch(() => {});
  }, [theme]);

  useEffect(() => {
    renameApi.setTitle(`${l10n.getString("ru-title")} - ${l10n.getString("app-name")}`).catch(() => {});
  }, [l10n]);

  return (
    <LocalizationProvider l10n={l10n}>
      <Main startup={startup} />
    </LocalizationProvider>
  );
}

type Message = { kind: "info" | "error"; text: string };

function pushHistory(list: string[], entry: string, max: number): string[] {
  if (!entry) return list;
  return [entry, ...list.filter((e) => e !== entry)].slice(0, max);
}

function Main({ startup }: { startup: Startup }) {
  const { l10n } = useLocalization();
  const t = useCallback(
    (id: string, args?: Record<string, string | number>) => l10n.getString(id, args),
    [l10n],
  );
  const [items, setItems] = useState<ItemRow[]>(startup.items);
  const [opts, setOpts] = useState<Options>(() => withDefaults(startup.ui.options));
  const [unchecked, setUnchecked] = useState<Set<number>>(() => new Set());
  const [result, setResult] = useState<PreviewResult | null>(null);
  const [filter, setFilter] = useState<"all" | "changed">("all");
  const [busy, setBusy] = useState(false);
  const [canUndo, setCanUndo] = useState(startup.can_undo);
  const [history, setHistory] = useState({
    search: startup.ui.search_history,
    replace: startup.ui.replace_history,
  });
  const [message, setMessage] = useState<Message | null>(null);
  const [prefs, setPrefs] = useState<Prefs>(startup.prefs);
  const [adding, setAdding] = useState(0);
  const [dragging, setDragging] = useState(false);
  const [collapsed, setCollapsed] = useState<Set<string>>(() => new Set());
  const maxHistory = prefs.max_history;

  const update = useCallback((patch: Partial<Options>) => setOpts((o) => ({ ...o, ...patch })), []);
  const updateArabic = useCallback(
    (patch: Partial<ArabicOptions>) => setOpts((o) => ({ ...o, arabic: { ...o.arabic, ...patch } })),
    [],
  );

  // Live preview, debounced; answers to older requests are dropped.
  const seq = useRef(0);
  useEffect(() => {
    const mine = ++seq.current;
    const timer = window.setTimeout(() => {
      renameApi
        .preview(opts, [...unchecked])
        .then((r) => {
          if (seq.current === mine) setResult(r);
        })
        .catch((e) => setMessage({ kind: "error", text: t("ru-error", { error: String(e) }) }));
    }, PREVIEW_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [opts, unchecked, items, t]);

  // Remember the options (the Rust side honours "remember the last options").
  useEffect(() => {
    const timer = window.setTimeout(() => renameApi.remember(opts).catch(() => {}), REMEMBER_DELAY_MS);
    return () => window.clearTimeout(timer);
  }, [opts]);

  // More paths from other Explorer launches (merged into this window).
  useEffect(() => {
    let disposed = false;
    let off: (() => void) | undefined;
    renameApi
      .onItemsChanged(() => {
        renameApi.items().then(setItems).catch(() => {});
      })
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

  // Settings may change in the settings window while this one is open.
  useEffect(() => {
    const refresh = () => renameApi.prefs().then(setPrefs).catch(() => {});
    window.addEventListener("focus", refresh);
    return () => window.removeEventListener("focus", refresh);
  }, []);

  const added = useCallback(
    (r: AddResult, fromPaste: boolean) => {
      setItems(r.items);
      if (r.truncated) {
        setMessage({ kind: "error", text: t("ru-limit-hit", { limit: r.limit }) });
      } else if (fromPaste && r.found === 0) {
        setMessage({ kind: "info", text: t("ru-paste-empty") });
      }
    },
    [t],
  );

  // Adding runs in Rust off the UI thread; a counter drives "Reading folders…".
  const addWith = useCallback(
    async (get: () => Promise<AddResult | null>, fromPaste = false) => {
      setAdding((n) => n + 1);
      try {
        const r = await get();
        if (r) added(r, fromPaste);
      } catch (e) {
        setMessage({ kind: "error", text: t("ru-error", { error: String(e) }) });
      } finally {
        setAdding((n) => n - 1);
      }
    },
    [added, t],
  );

  const addPaths = (pick: () => Promise<string[]>) =>
    addWith(async () => {
      const paths = await pick();
      return paths.length > 0 ? renameApi.addPaths(paths) : null;
    });

  // Quick Folders opens on the first listed folder (or the folder of the
  // first listed file).
  const openFolders = () => {
    const first = items.find((it) => it.depth === 0);
    const target = first ? (first.is_dir ? `${first.parent}\\${first.name}` : first.parent) : null;
    renameApi.openFolders(target).catch((e) => setMessage({ kind: "error", text: t("ru-error", { error: String(e) }) }));
  };

  const paste = useCallback(() => addWith(() => renameApi.pastePaths(), true), [addWith]);

  // Drag and drop anywhere on the window (the webview reports file paths).
  const dropOn = prefs.drag_drop;
  useEffect(() => {
    if (!dropOn) {
      setDragging(false);
      return;
    }
    let disposed = false;
    let off: (() => void) | undefined;
    renameApi
      .onDragDrop((e) => {
        if (e.type === "enter" || e.type === "over") setDragging(true);
        else if (e.type === "leave") setDragging(false);
        else {
          setDragging(false);
          if (e.paths.length > 0) addWith(() => renameApi.addPaths(e.paths));
        }
      })
      .then((f) => {
        if (disposed) f();
        else off = f;
      })
      .catch(() => {});
    return () => {
      disposed = true;
      off?.();
    };
  }, [dropOn, addWith]);

  // Ctrl+V outside text fields pastes files copied in File Explorer. The
  // physical key is checked so it also works with an Arabic keyboard layout.
  const pasteOn = prefs.paste;
  useEffect(() => {
    if (!pasteOn) return;
    const onKey = (e: KeyboardEvent) => {
      if (e.ctrlKey && !e.altKey && !e.metaKey && e.code === "KeyV" && !inTextField(e.target)) {
        e.preventDefault();
        paste();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [pasteOn, paste]);

  const rows: PreviewRow[] = result?.rows ?? [];
  const ends = useMemo(() => subtreeEnds(items), [items]);
  const folding = filter === "all";
  const visible = useMemo(() => {
    const out: number[] = [];
    for (let i = 0; i < items.length; i++) {
      const r = rows[i];
      if (filter === "all" || (r && r.new_name !== null && r.status !== "excluded")) out.push(i);
      if (folding && items[i].is_dir && collapsed.has(keyOf(items[i]))) i = ends[i] - 1;
    }
    return out;
  }, [items, rows, filter, folding, collapsed, ends]);

  const hasTree = useMemo(() => items.some((it, i) => it.is_dir && ends[i] > i + 1), [items, ends]);
  const toggleFold = (key: string) =>
    setCollapsed((c) => {
      const next = new Set(c);
      if (next.has(key)) next.delete(key);
      else next.add(key);
      return next;
    });
  const collapseAll = () =>
    setCollapsed(new Set(items.filter((it, i) => it.is_dir && ends[i] > i + 1).map(keyOf)));
  const expandAll = () => setCollapsed(new Set());

  const report = (r: RunResult, doneId: string) => {
    const done = t(doneId, { count: r.renamed });
    if (r.failed.length > 0) {
      const first = r.failed[0];
      setMessage({
        kind: "error",
        text: `${done} ${t("ru-failed", { count: r.failed.length, error: `${first.name}: ${first.error}` })}`,
      });
    } else {
      setMessage({ kind: "info", text: done });
    }
  };

  const run = async (action: () => Promise<RunResult>, doneId: string) => {
    setBusy(true);
    setMessage(null);
    try {
      const r = await action();
      setItems(await renameApi.items());
      setUnchecked(new Set());
      setCanUndo(r.can_undo);
      report(r, doneId);
      return true;
    } catch (e) {
      setMessage({ kind: "error", text: t("ru-error", { error: String(e) }) });
      return false;
    } finally {
      setBusy(false);
    }
  };

  const rename = async () => {
    if (await run(() => renameApi.apply(opts, [...unchecked]), "ru-done")) {
      setHistory((h) => ({
        search: pushHistory(h.search, opts.search, maxHistory),
        replace: pushHistory(h.replace, opts.replace, maxHistory),
      }));
    }
  };

  const undo = () => run(() => renameApi.undo(), "ru-undone");

  const toggle = (i: number) =>
    setUnchecked((s) => {
      const next = new Set(s);
      if (next.has(i)) next.delete(i);
      else next.add(i);
      return next;
    });

  const allChecked = unchecked.size === 0;
  const toggleAll = () =>
    setUnchecked(allChecked ? new Set(items.map((_, i) => i)) : new Set());

  const renamable = result?.renamable ?? 0;
  const conflicts = result?.conflicts ?? 0;
  const regexError = result?.error ?? null;

  return (
    <div className="rn-app">
      <header className="rn-header">
        <div className="rn-title">
          <span className="hero-icon" data-on="true">
            <RenameIcon size={22} />
          </span>
          <h1>{t("ru-title")}</h1>
        </div>
        <div className="rn-actions">
          <Button onClick={undo} disabled={!canUndo || busy}>
            {t("ru-undo")}
          </Button>
          <Button
            variant="primary"
            onClick={rename}
            disabled={busy || renamable === 0 || regexError !== null}
          >
            {busy ? t("ru-renaming") : t("ru-rename")}
          </Button>
        </div>
      </header>

      <div className="rn-body">
        <OptionsPanel
          opts={opts}
          update={update}
          updateArabic={updateArabic}
          history={history}
          regexError={regexError}
        />

        <section className="rn-preview" aria-label={t("ru-col-new")}>
          <div className="rn-toolbar">
            <Segmented
              label={t("ru-filter")}
              value={filter}
              onChange={setFilter}
              options={[
                { value: "all", label: t("ru-filter-all") },
                { value: "changed", label: t("ru-filter-changed") },
              ]}
            />
            <div className="rn-counts" aria-live="polite">
              <span>{t("ru-count-total", { count: items.length })}</span>
              <span className="rn-count-rename">{t("ru-count-rename", { count: renamable })}</span>
              {conflicts > 0 && (
                <span className="rn-count-conflicts">{t("ru-count-conflicts", { count: conflicts })}</span>
              )}
            </div>
            <div className="rn-add">
              {adding > 0 && (
                <span className="rn-scanning" role="status">
                  <span className="rn-spinner" aria-hidden="true" />
                  {t("ru-scanning")}
                </span>
              )}
              <Button variant="ghost" onClick={() => addPaths(renameApi.pickFiles)}>
                {t("ru-add-files")}
              </Button>
              <Button variant="ghost" onClick={() => addPaths(renameApi.pickFolder)}>
                {t("ru-add-folder")}
              </Button>
              {prefs.paste && (
                <Button variant="ghost" onClick={paste} title={t("ru-paste-hint")}>
                  {t("ru-paste")}
                </Button>
              )}
              {prefs.quick_folders && (
                <Button variant="ghost" onClick={openFolders} title={t("ru-create-folders-hint")}>
                  {t("ru-create-folders")}
                </Button>
              )}
            </div>
          </div>
          {hasTree && folding && (
            <div className="rn-fold-actions">
              <button type="button" className="rn-link" onClick={expandAll} disabled={collapsed.size === 0}>
                {t("ru-expand-all")}
              </button>
              <button type="button" className="rn-link" onClick={collapseAll}>
                {t("ru-collapse-all")}
              </button>
            </div>
          )}

          <div className="rn-table" role="table" aria-rowcount={visible.length + 1}>
            <div className="rn-row rn-head" role="row">
              <span role="columnheader" className="rn-check">
                <input
                  type="checkbox"
                  aria-label={t("ru-select-all")}
                  checked={allChecked}
                  ref={(el) => {
                    if (el) el.indeterminate = !allChecked && unchecked.size < items.length;
                  }}
                  onChange={toggleAll}
                  disabled={items.length === 0}
                />
              </span>
              <span role="columnheader">{t("ru-col-current")}</span>
              <span role="columnheader">{t("ru-col-new")}</span>
            </div>
            {items.length === 0 ? (
              <div className="rn-empty">
                <p>{t("ru-empty")}</p>
                {prefs.drag_drop && <p>{t("ru-empty-drop")}</p>}
                {prefs.paste && <p>{t("ru-empty-paste")}</p>}
              </div>
            ) : visible.length === 0 ? (
              <p className="rn-empty">{t("ru-no-match")}</p>
            ) : (
              <VirtualRows count={visible.length}>
                {(v) => {
                  const i = visible[v];
                  const item = items[i];
                  const inside = item.is_dir ? ends[i] - i - 1 : 0;
                  const key = keyOf(item);
                  return (
                    <ItemLine
                      item={item}
                      row={rows[i]}
                      checked={!unchecked.has(i)}
                      onToggle={() => toggle(i)}
                      inside={inside}
                      fold={folding && inside > 0 ? { open: !collapsed.has(key), toggle: () => toggleFold(key) } : null}
                    />
                  );
                }}
              </VirtualRows>
            )}
          </div>

          {message && (
            <div className="rn-message" data-kind={message.kind} role="status">
              {message.text}
            </div>
          )}
        </section>
      </div>
      {dragging && (
        <div className="rn-drop" aria-hidden="true">
          <div className="rn-drop-card">
            <strong>{t("ru-drop-title")}</strong>
            <span>{t("ru-drop-hint")}</span>
          </div>
        </div>
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Preview rows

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
      <div key={v} className="rn-line" role="row" style={{ insetBlockStart: v * ROW_HEIGHT }}>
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

function FileGlyph() {
  return (
    <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="1.7" aria-hidden="true">
      <path d="M6 3h8l4 4v14H6z" />
      <path d="M14 3v4h4" />
    </svg>
  );
}

// File names and search/replace patterns are shown left to right in both
// languages: an auto direction would turn "رحلة_001.jpg" into "jpg.001_رحلة"
// and scramble patterns such as "${start=1}". <bdi> still isolates them from
// the surrounding RTL text.
function Chevron() {
  return (
    <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth="2.4" aria-hidden="true">
      <path d="M9 5l7 7-7 7" />
    </svg>
  );
}

function ItemLine(props: {
  item: ItemRow;
  row: PreviewRow | undefined;
  checked: boolean;
  onToggle: () => void;
  /** Items inside a folder (its whole subtree). */
  inside: number;
  fold: { open: boolean; toggle: () => void } | null;
}) {
  const { l10n } = useLocalization();
  const { item, row } = props;
  const status = row?.status ?? "unchanged";
  const reason = row?.conflict ? l10n.getString(`ru-conflict-${row.conflict}`) : null;
  const kind = l10n.getString(item.is_dir ? "ru-folder" : "ru-file");
  return (
    <>
      <span role="cell" className="rn-check">
        <input type="checkbox" checked={props.checked} onChange={props.onToggle} aria-label={item.name} />
      </span>
      <span
        role="cell"
        className="rn-name"
        style={{ paddingInlineStart: Math.min(item.depth, 12) * 16 }}
        title={`${item.parent}\\${item.name}`}
        data-excluded={status === "excluded"}
      >
        {props.fold ? (
          <button
            type="button"
            className="rn-chevron"
            data-open={props.fold.open}
            aria-expanded={props.fold.open}
            aria-label={l10n.getString(props.fold.open ? "ru-collapse" : "ru-expand")}
            title={l10n.getString(props.fold.open ? "ru-collapse" : "ru-expand")}
            onClick={props.fold.toggle}
          >
            <Chevron />
          </button>
        ) : (
          <span className="rn-chevron-space" />
        )}
        <span className="rn-glyph" title={kind}>
          {item.is_dir ? <FolderGlyph /> : <FileGlyph />}
        </span>
        <bdi className="rn-text" dir="ltr">{item.name}</bdi>
        {props.inside > 0 && (
          <span className="rn-badge" title={l10n.getString("ru-folder-items", { count: props.inside })}>
            <bdi dir="ltr">{props.inside}</bdi>
          </span>
        )}
      </span>
      <span role="cell" className="rn-new" data-status={status} title={reason ?? undefined}>
        {row?.new_name ? <bdi className="rn-text" dir="ltr">{row.new_name}</bdi> : <span className="rn-dash">—</span>}
        {reason && <span className="rn-reason">{reason}</span>}
      </span>
    </>
  );
}

// ---------------------------------------------------------------------------
// Options

function Field(props: { label: string; htmlFor?: string; children: ReactNode }) {
  return (
    <div className="rn-field">
      {props.htmlFor ? (
        <label htmlFor={props.htmlFor}>{props.label}</label>
      ) : (
        <span className="rn-field-label">{props.label}</span>
      )}
      {props.children}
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

function Panel(props: { title: string; children: ReactNode }) {
  return (
    <section className="rn-panel">
      <h2>{props.title}</h2>
      {props.children}
    </section>
  );
}

/** The offered levels, plus the current one when it is deeper. */
function levelChoices(current: number): number[] {
  return LEVEL_CHOICES.includes(current) ? LEVEL_CHOICES : [...LEVEL_CHOICES, current];
}

const HELP: { token: string; id: string }[] = [
  { token: "${start=1,increment=1,padding=3}", id: "ru-help-counter" },
  { token: "$YYYY-$MM-$DD $hh.$mm.$ss", id: "ru-help-dates" },
  { token: "$MMMM $DDDD", id: "ru-help-names" },
  { token: "$1", id: "ru-help-capture" },
  { token: "$$", id: "ru-help-dollar" },
];

function OptionsPanel(props: {
  opts: Options;
  update: (p: Partial<Options>) => void;
  updateArabic: (p: Partial<ArabicOptions>) => void;
  history: { search: string[]; replace: string[] };
  regexError: string | null;
}) {
  const { l10n } = useLocalization();
  const t = (id: string, args?: Record<string, string>) => l10n.getString(id, args);
  const { opts, update, updateArabic } = props;
  const ids = {
    search: useId(),
    replace: useId(),
    searchList: useId(),
    replaceList: useId(),
    textCase: useId(),
    digits: useId(),
    levels: useId(),
  };
  const replaceRef = useRef<HTMLInputElement>(null);

  const insert = (token: string) => {
    const el = replaceRef.current;
    const at = el?.selectionStart ?? opts.replace.length;
    const end = el?.selectionEnd ?? at;
    update({ replace: opts.replace.slice(0, at) + token + opts.replace.slice(end) });
    requestAnimationFrame(() => {
      el?.focus();
      el?.setSelectionRange(at + token.length, at + token.length);
    });
  };

  return (
    <aside className="rn-options">
      <Panel title={t("ru-group-search")}>
        <Field label={t("ru-search")} htmlFor={ids.search}>
          <input
            id={ids.search}
            className="rn-input"
            dir="ltr"
            spellCheck={false}
            autoFocus
            list={ids.searchList}
            placeholder={t("ru-search-placeholder")}
            value={opts.search}
            aria-invalid={props.regexError !== null}
            onChange={(e) => update({ search: e.target.value })}
          />
          <datalist id={ids.searchList}>
            {props.history.search.map((h) => (
              <option key={h} value={h} />
            ))}
          </datalist>
        </Field>
        {props.regexError && (
          <p className="rn-error" role="alert" dir="auto">
            {t("ru-regex-error", { error: props.regexError })}
          </p>
        )}
        <Field label={t("ru-replace")} htmlFor={ids.replace}>
          <input
            id={ids.replace}
            ref={replaceRef}
            className="rn-input"
            dir="ltr"
            spellCheck={false}
            list={ids.replaceList}
            placeholder={t("ru-replace-placeholder")}
            value={opts.replace}
            onChange={(e) => update({ replace: e.target.value })}
          />
          <datalist id={ids.replaceList}>
            {props.history.replace.map((h) => (
              <option key={h} value={h} />
            ))}
          </datalist>
        </Field>
        <Toggle label={t("ru-use-regex")} checked={opts.use_regex} onChange={(v) => update({ use_regex: v })} />
        <Toggle label={t("ru-match-all")} checked={opts.match_all} onChange={(v) => update({ match_all: v })} />
        <Toggle
          label={t("ru-case-sensitive")}
          checked={opts.case_sensitive}
          onChange={(v) => update({ case_sensitive: v })}
        />
        <details className="rn-help">
          <summary>{t("ru-help-title")}</summary>
          <ul>
            {HELP.map((h) => (
              <li key={h.token}>
                <button type="button" className="rn-token" dir="ltr" onClick={() => insert(h.token)}>
                  {h.token}
                </button>
                <span>{t(h.id)}</span>
              </li>
            ))}
          </ul>
        </details>
      </Panel>

      <Panel title={t("ru-group-apply")}>
        <Segmented<ApplyTo>
          label={t("ru-group-apply")}
          value={opts.apply_to}
          onChange={(v) => update({ apply_to: v })}
          options={[
            { value: "both", label: t("ru-apply-both") },
            { value: "name_only", label: t("ru-apply-name") },
            { value: "extension_only", label: t("ru-apply-ext") },
          ]}
        />
      </Panel>

      <Panel title={t("ru-group-include")}>
        <Toggle label={t("ru-include-files")} checked={opts.include_files} onChange={(v) => update({ include_files: v })} />
        <Toggle
          label={t("ru-include-folders")}
          checked={opts.include_folders}
          onChange={(v) => update({ include_folders: v })}
        />
        <Toggle
          label={t("ru-include-subfolders")}
          checked={opts.include_subfolders}
          onChange={(v) => update({ include_subfolders: v })}
        />
        <Field label={t("ru-subfolder-levels")} htmlFor={ids.levels}>
          <Select<string>
            id={ids.levels}
            value={String(opts.subfolder_levels)}
            disabled={!opts.include_subfolders}
            onChange={(v) => update({ subfolder_levels: Number(v) })}
            options={levelChoices(opts.subfolder_levels).map((n) => ({
              value: String(n),
              label: n === 0 ? t("ru-levels-all") : l10n.getString("ru-levels-count", { count: n }),
            }))}
          />
          <span className="rn-field-hint">{t("ru-subfolder-levels-hint")}</span>
        </Field>
      </Panel>

      <Panel title={t("ru-group-case")}>
        <Select<TextCase>
          id={ids.textCase}
          value={opts.text_case}
          onChange={(v) => update({ text_case: v })}
          options={[
            { value: "none", label: t("ru-case-none") },
            { value: "upper", label: t("ru-case-upper") },
            { value: "lower", label: t("ru-case-lower") },
            { value: "title", label: t("ru-case-title") },
            { value: "capitalize", label: t("ru-case-capitalize") },
            { value: "sentence", label: t("ru-case-sentence") },
          ]}
        />
      </Panel>

      <Panel title={t("ru-group-arabic")}>
        <Toggle
          label={t("ru-ar-tashkeel")}
          checked={opts.arabic.strip_tashkeel}
          onChange={(v) => updateArabic({ strip_tashkeel: v })}
        />
        <Toggle
          label={t("ru-ar-tatweel")}
          checked={opts.arabic.strip_tatweel}
          onChange={(v) => updateArabic({ strip_tatweel: v })}
        />
        <Toggle
          label={t("ru-ar-hamza")}
          checked={opts.arabic.normalize_hamza}
          onChange={(v) => updateArabic({ normalize_hamza: v })}
        />
        <Toggle label={t("ru-ar-taa")} checked={opts.arabic.taa_marbuta} onChange={(v) => updateArabic({ taa_marbuta: v })} />
        <Toggle
          label={t("ru-ar-alef-maqsura")}
          checked={opts.arabic.alef_maqsura}
          onChange={(v) => updateArabic({ alef_maqsura: v })}
        />
        <Field label={t("ru-ar-digits")} htmlFor={ids.digits}>
          <Select<Digits>
            id={ids.digits}
            value={opts.arabic.digits}
            onChange={(v) => updateArabic({ digits: v })}
            options={[
              { value: "keep", label: t("ru-digits-keep") },
              { value: "western", label: t("ru-digits-western") },
              { value: "arabic_indic", label: t("ru-digits-indic") },
            ]}
          />
        </Field>
      </Panel>

      <Panel title={t("ru-group-dates")}>
        <Field label={t("ru-time-source")}>
          <Segmented<"modified" | "created">
            label={t("ru-time-source")}
            value={opts.time_source}
            onChange={(v) => update({ time_source: v })}
            options={[
              { value: "modified", label: t("ru-time-modified") },
              { value: "created", label: t("ru-time-created") },
            ]}
          />
        </Field>
        <Field label={t("ru-date-names")}>
          <Segmented<"en" | "ar">
            label={t("ru-date-names")}
            value={opts.date_names}
            onChange={(v) => update({ date_names: v })}
            options={[
              { value: "en", label: t("ru-names-en") },
              { value: "ar", label: t("ru-names-ar") },
            ]}
          />
        </Field>
      </Panel>
    </aside>
  );
}
