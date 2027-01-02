// Disk space map ("خريطة المساحة"): pick a drive or folder, watch the scan,
// then explore what takes the space in a treemap or sunburst next to
// sortable lists (largest folders, largest files, by type). Double-click a
// folder to open it, use the breadcrumb or Backspace to go up. "Show in
// Explorer" and "Move to Recycle Bin" (after confirming) act on the
// selection. Sizes and totals come from Rust (samtix-utilities-core).

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type ReactNode, type RefObject } from "react";
import type { Lang } from "../../api";
import { Button, Segmented } from "../../components/Controls";
import { TreemapIcon } from "../../components/Icons";
import {
  utilApi,
  type DirRow,
  type DmStartup,
  type DmView,
  type Done,
  type Drive,
  type ExtRow,
  type FileRow,
  type Lists,
  type NodeView,
  type Progress,
  type Target,
  type TreeView,
} from "../api";
import { digits, formatNumber, useBytes, useConfirm, useDocument } from "../shared";
import { arcPath, extColor, inset, mirror, PALETTE, squarify, sunburst, type Rect } from "./layout";

type Chart = "treemap" | "sunburst";
type Phase = { kind: "pick" } | { kind: "scanning"; path: string; progress: Progress | null } | { kind: "ready"; done: Done };

/** What the action bar works on. */
interface Selection {
  label: string;
  size: number;
  kind: "dir" | "file" | "others";
  target: Target | null;
  path: string;
  node?: number;
}

const ROOT = 0;

function extOf(name: string): string {
  const i = name.lastIndexOf(".");
  return i > 0 ? name.slice(i + 1).toLowerCase() : "";
}

export function DiskMapApp({ startup }: { startup: DmStartup }) {
  const { lang, l10n } = useDocument(startup, "dm-window-title");
  return (
    <LocalizationProvider l10n={l10n}>
      <DiskMap startup={startup} lang={lang} />
    </LocalizationProvider>
  );
}

function DiskMap({ startup, lang }: { startup: DmStartup; lang: Lang }) {
  const { l10n } = useLocalization();
  const bytes = useBytes(lang);
  const [phase, setPhase] = useState<Phase>({ kind: "pick" });
  const [drives, setDrives] = useState<Drive[]>(startup.drives);
  const [chart, setChart] = useState<Chart>(startup.settings.chart === "sunburst" ? "sunburst" : "treemap");
  const [node, setNode] = useState(ROOT);
  const [view, setView] = useState<DmView | null>(null);
  const [lists, setLists] = useState<Lists | null>(null);
  const [selection, setSelection] = useState<Selection | null>(null);
  const [message, setMessage] = useState<string | null>(null);
  const [dialog, confirm] = useConfirm();

  const scan = useCallback(
    (path: string) => {
      setMessage(null);
      setSelection(null);
      setView(null);
      setLists(null);
      setNode(ROOT);
      setPhase({ kind: "scanning", path, progress: null });
      utilApi.dmScan(path).catch((e) => {
        setPhase({ kind: "pick" });
        setMessage(String(e) === "not-a-folder" ? l10n.getString("dm-error-not-folder", { path }) : String(e));
      });
    },
    [l10n],
  );

  // Events from the scan thread and from forwarded launches.
  useEffect(() => {
    const offs: Promise<() => void>[] = [
      utilApi.onDmProgress((progress) =>
        setPhase((p) => (p.kind === "scanning" ? { ...p, progress } : p)),
      ),
      utilApi.onDmDone((done) => setPhase({ kind: "ready", done })),
      utilApi.onDmOpenPath((path) => scan(path)),
    ];
    return () => offs.forEach((o) => o.then((f) => f()).catch(() => {}));
  }, [scan]);

  // A folder from the Explorer menu: scan it right away.
  const started = useRef(false);
  useEffect(() => {
    if (!started.current && startup.initial_path) {
      started.current = true;
      scan(startup.initial_path);
    }
  }, [scan, startup.initial_path]);

  const refresh = useCallback(async (id: number) => {
    const [v, l] = await Promise.all([utilApi.dmView(id, 2), utilApi.dmLists()]);
    setView(v);
    setLists(l);
  }, []);

  useEffect(() => {
    if (phase.kind === "ready") refresh(node).catch((e) => setMessage(String(e)));
  }, [phase, node, refresh]);

  const open = (id: number) => {
    setSelection(null);
    setNode(id);
  };

  const up = useCallback(() => {
    const a = view?.ancestors;
    if (a && a.length > 1) {
      setSelection(null);
      setNode(a[a.length - 2].id);
    }
  }, [view]);

  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      const t = e.target as HTMLElement | null;
      if (t?.closest("input, textarea, dialog")) return;
      if (e.key === "Backspace" || (e.altKey && e.key === "ArrowUp")) {
        e.preventDefault();
        up();
      }
    };
    window.addEventListener("keydown", onKey);
    return () => window.removeEventListener("keydown", onKey);
  }, [up]);

  const selectNode = (n: NodeView, path: string) =>
    setSelection({
      label: n.kind === "others" ? l10n.getString("dm-others", { count: n.files }) : n.name,
      size: n.size,
      kind: n.kind,
      target: n.kind === "others" ? null : { node: n.id },
      path,
      node: n.id,
    });

  const childPath = (n: NodeView) => (view ? joinPath(view.path, n.name) : n.name);

  const recycle = async (sel: Selection) => {
    if (!sel.target) return;
    const ok = await confirm({
      title: l10n.getString("dm-recycle-title"),
      body: (
        <>
          <p>{l10n.getString(sel.kind === "dir" ? "dm-recycle-body-folder" : "dm-recycle-body-file")}</p>
          <p className="util-dialog-path" dir="ltr">
            {sel.path}
          </p>
          <p>{l10n.getString("dm-recycle-size", { size: bytes(sel.size) })}</p>
        </>
      ),
      confirm: l10n.getString("dm-recycle"),
      danger: true,
    });
    if (!ok) return;
    try {
      const r = await utilApi.dmRecycle(sel.target);
      if (r.status === "done") {
        setSelection(null);
        setMessage(l10n.getString("dm-recycled", { name: sel.label }));
        await refresh(sel.node === node ? (view?.ancestors.at(-2)?.id ?? ROOT) : node);
        if (sel.node === node) setNode(view?.ancestors.at(-2)?.id ?? ROOT);
      } else if (r.status === "failed") {
        setMessage(l10n.getString("dm-recycle-failed", { error: r.error }));
      }
    } catch (e) {
      setMessage(String(e));
    }
  };

  const pickFolder = async () => {
    const p = await utilApi.pickFolder();
    if (p) scan(p);
  };

  return (
    <div className="util-app dm-app">
      <header className="util-header">
        <span className="util-header-icon">
          <TreemapIcon size={20} />
        </span>
        <h1 className="util-title">{l10n.getString("dm-window-title")}</h1>
        <div className="util-header-actions">
          {phase.kind !== "scanning" && (
            <>
              <Button variant="ghost" onClick={() => setPhase({ kind: "pick" })}>
                {l10n.getString("dm-new-scan")}
              </Button>
              <Button onClick={pickFolder}>{l10n.getString("dm-choose-folder")}</Button>
            </>
          )}
        </div>
      </header>

      {message && (
        <div className="util-message" role="status">
          <span>{message}</span>
          <button type="button" className="icon-btn" aria-label={l10n.getString("util-dismiss")} onClick={() => setMessage(null)}>
            ×
          </button>
        </div>
      )}

      {phase.kind === "pick" && (
        <DrivePicker
          drives={drives}
          lang={lang}
          onScan={scan}
          onPickFolder={pickFolder}
          onRefresh={() => utilApi.dmDrives().then(setDrives).catch(() => {})}
        />
      )}

      {phase.kind === "scanning" && <Scanning path={phase.path} progress={phase.progress} lang={lang} />}

      {phase.kind === "ready" && view && (
        <div className="dm-body">
          <section className="dm-main" aria-label={l10n.getString("dm-chart-label")}>
            <div className="dm-toolbar">
              <Breadcrumb ancestors={view.ancestors} root={phase.done.root} onOpen={open} />
              <Segmented
                label={l10n.getString("dm-chart-label")}
                value={chart}
                options={[
                  { value: "treemap", label: l10n.getString("dm-view-treemap") },
                  { value: "sunburst", label: l10n.getString("dm-view-sunburst") },
                ]}
                onChange={setChart}
              />
            </div>
            <Summary done={phase.done} view={view} lang={lang} />
            <div className="dm-chart">
              {chart === "treemap" ? (
                <Treemap
                  tree={view.tree}
                  rtl={lang === "ar"}
                  selected={selection?.node}
                  bytes={bytes}
                  onSelect={(n) => selectNode(n, childPath(n))}
                  onOpen={open}
                />
              ) : (
                <Sunburst
                  tree={view.tree}
                  selected={selection?.node}
                  bytes={bytes}
                  onSelect={(n) => selectNode(n, childPath(n))}
                  onOpen={open}
                  onUp={up}
                />
              )}
            </div>
            <p className="dm-hint">{l10n.getString("dm-hint")}</p>
            <ActionBar
              selection={selection}
              bytes={bytes}
              onReveal={(s) => s.target && utilApi.dmReveal(s.target).catch((e) => setMessage(String(e)))}
              onRecycle={recycle}
              onOpen={(s) => s.node !== undefined && s.kind === "dir" && open(s.node)}
            />
          </section>
          {lists && (
            <ListsPanel
              lists={lists}
              lang={lang}
              bytes={bytes}
              onOpenDir={(d) => open(d.id)}
              onSelectDir={(d) => selectNode(d, d.path)}
              onSelectFile={(f) =>
                setSelection({ label: f.name, size: f.size, kind: "file", target: { dir: f.dir, name: f.name }, path: f.path })
              }
              selectedPath={selection?.path}
            />
          )}
        </div>
      )}
      {dialog}
    </div>
  );
}

function joinPath(dir: string, name: string): string {
  return dir.endsWith("\\") || dir.endsWith("/") ? `${dir}${name}` : `${dir}\\${name}`;
}

// ----- start screen --------------------------------------------------------------

function DrivePicker(props: {
  drives: Drive[];
  lang: Lang;
  onScan: (path: string) => void;
  onPickFolder: () => void;
  onRefresh: () => void;
}) {
  const { l10n } = useLocalization();
  const bytes = useBytes(props.lang);
  return (
    <div className="dm-picker">
      <h2 className="util-section-title">{l10n.getString("dm-pick-title")}</h2>
      <div className="dm-drives">
        {props.drives.map((d) => {
          const used = d.total - d.free;
          const pct = d.total > 0 ? used / d.total : 0;
          return (
            <button key={d.path} type="button" className="dm-drive" onClick={() => props.onScan(d.path)}>
              <span className="dm-drive-name">
                <bdi dir="ltr">{d.path}</bdi> {d.label && <span className="dm-drive-label">{d.label}</span>}
              </span>
              <span className="dm-meter" aria-hidden>
                <span className="dm-meter-fill" data-full={pct > 0.9} style={{ inlineSize: `${pct * 100}%` }} />
              </span>
              <span className="dm-drive-free">
                {l10n.getString("dm-drive-free", { free: bytes(d.free), total: bytes(d.total) })}
              </span>
            </button>
          );
        })}
      </div>
      <div className="dm-picker-actions">
        <Button variant="primary" onClick={props.onPickFolder}>
          {l10n.getString("dm-choose-folder")}
        </Button>
        <Button variant="ghost" onClick={props.onRefresh}>
          {l10n.getString("dm-refresh-drives")}
        </Button>
      </div>
      <p className="dm-hint">{l10n.getString("dm-pick-hint")}</p>
    </div>
  );
}

function Scanning({ path, progress, lang }: { path: string; progress: Progress | null; lang: Lang }) {
  const { l10n } = useLocalization();
  const bytes = useBytes(lang);
  const p = progress ?? { files: 0, dirs: 0, bytes: 0, errors: 0, elapsed_ms: 0 };
  return (
    <div className="dm-scanning" role="status" aria-live="polite">
      <div className="dm-spinner" aria-hidden />
      <h2 className="util-section-title">{l10n.getString("dm-scanning")}</h2>
      <p className="dm-scan-path" dir="ltr">
        {path}
      </p>
      <dl className="dm-stats">
        <div>
          <dt>{l10n.getString("dm-stat-size")}</dt>
          <dd>{bytes(p.bytes)}</dd>
        </div>
        <div>
          <dt>{l10n.getString("dm-stat-files")}</dt>
          <dd>{formatNumber(p.files, lang)}</dd>
        </div>
        <div>
          <dt>{l10n.getString("dm-stat-folders")}</dt>
          <dd>{formatNumber(p.dirs, lang)}</dd>
        </div>
        <div>
          <dt>{l10n.getString("dm-stat-time")}</dt>
          <dd>{digits((p.elapsed_ms / 1000).toFixed(1), lang)} {l10n.getString("util-unit-s")}</dd>
        </div>
      </dl>
      <Button onClick={() => utilApi.dmCancel().catch(() => {})}>{l10n.getString("dm-cancel")}</Button>
    </div>
  );
}

function Summary({ done, view, lang }: { done: Done; view: DmView; lang: Lang }) {
  const { l10n } = useLocalization();
  const bytes = useBytes(lang);
  const t = view.tree;
  return (
    <p className="dm-summary">
      <strong>{bytes(t.size)}</strong>
      <span>{l10n.getString("dm-summary", { files: formatNumber(t.files, lang), folders: formatNumber(t.dirs, lang) })}</span>
      {done.cancelled && <span className="dm-badge">{l10n.getString("dm-partial")}</span>}
      {done.errors > 0 && (
        <span className="dm-badge" title={l10n.getString("dm-errors-hint")}>
          {l10n.getString("dm-errors", { count: done.errors })}
        </span>
      )}
    </p>
  );
}

function Breadcrumb({ ancestors, root, onOpen }: { ancestors: NodeView[]; root: string; onOpen: (id: number) => void }) {
  const { l10n } = useLocalization();
  return (
    <nav className="dm-crumbs" aria-label={l10n.getString("dm-breadcrumb")}>
      <ol dir="ltr">
        {ancestors.map((a, i) => {
          const last = i === ancestors.length - 1;
          const name = i === 0 ? root : a.name;
          return (
            <li key={a.id}>
              {last ? (
                <span aria-current="page">{name}</span>
              ) : (
                <button type="button" className="link" onClick={() => onOpen(a.id)}>
                  {name}
                </button>
              )}
            </li>
          );
        })}
      </ol>
    </nav>
  );
}

// ----- charts ----------------------------------------------------------------------

function useSize(): [RefObject<HTMLDivElement | null>, { w: number; h: number }] {
  const ref = useRef<HTMLDivElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  useLayoutEffect(() => {
    const el = ref.current;
    if (!el) return;
    const ro = new ResizeObserver(([e]) => setSize({ w: e.contentRect.width, h: e.contentRect.height }));
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, size];
}

function colorOf(n: NodeView, index: number): string {
  if (n.kind === "others") return "var(--border)";
  if (n.kind === "file") return extColor(extOf(n.name));
  return PALETTE[index % PALETTE.length];
}

const HEADER = 20;

function Treemap(props: {
  tree: TreeView;
  rtl: boolean;
  selected?: number;
  bytes: (n: number) => string;
  onSelect: (n: NodeView) => void;
  onOpen: (id: number) => void;
}) {
  const { l10n } = useLocalization();
  const [ref, size] = useSize();
  const placed = useMemo(
    () => squarify(props.tree.children, (c) => c.size, { x: 0, y: 0, w: size.w, h: size.h }),
    [props.tree, size],
  );
  const box = (r: Rect) => (props.rtl ? mirror(r, size.w) : r);
  const style = (r: Rect) => ({ left: r.x, top: r.y, width: r.w, height: r.h });

  const tile = (n: TreeView, r: Rect, color: string, depth: number): ReactNode => {
    const big = r.w > 70 && r.h > 34;
    const inner = depth === 1 && n.children.length > 0 && r.w > 60 && r.h > 50;
    const kids = inner ? squarify(n.children, (c) => c.size, { x: 0, y: 0, w: r.w - 6, h: r.h - HEADER - 4 }) : [];
    const label = n.kind === "others" ? l10n.getString("dm-others", { count: n.files }) : n.name;
    return (
      <div
        key={n.id}
        className="dmt-tile"
        data-kind={n.kind}
        data-depth={depth}
        data-selected={props.selected === n.id}
        // Nested tiles are already mirrored inside their parent.
        style={{ ...style(depth === 1 ? box(r) : r), "--tile": color } as CSSProperties}
        role="button"
        tabIndex={depth === 1 ? 0 : -1}
        aria-label={`${label}, ${props.bytes(n.size)}`}
        title={`${label}\n${props.bytes(n.size)}`}
        onClick={(e) => {
          e.stopPropagation();
          props.onSelect(n);
        }}
        onDoubleClick={(e) => {
          e.stopPropagation();
          if (n.kind === "dir") props.onOpen(n.id);
        }}
        onKeyDown={(e) => {
          if (e.key === "Enter" && n.kind === "dir") props.onOpen(n.id);
          if (e.key === " ") {
            e.preventDefault();
            props.onSelect(n);
          }
        }}
      >
        {big && (
          <span className="dmt-label">
            <bdi>{label}</bdi> <span className="dmt-size">{props.bytes(n.size)}</span>
          </span>
        )}
        {inner && (
          <div className="dmt-inner" style={{ top: HEADER, insetInlineStart: 3, width: r.w - 6, height: r.h - HEADER - 4 }}>
            {kids.map((k) => {
              const kr = props.rtl ? mirror(k.rect, r.w - 6) : k.rect;
              return tile(k.item, inset(kr, 0.5), k.item.kind === "file" ? extColor(extOf(k.item.name)) : color, 2);
            })}
          </div>
        )}
      </div>
    );
  };

  return (
    <div className="dmt" ref={ref}>
      {placed.map((p, i) => tile(p.item, inset(p.rect, 1), colorOf(p.item, i), 1))}
      {placed.length === 0 && size.w > 0 && <p className="dm-empty">{l10n.getString("dm-empty")}</p>}
    </div>
  );
}

function Sunburst(props: {
  tree: TreeView;
  selected?: number;
  bytes: (n: number) => string;
  onSelect: (n: NodeView) => void;
  onOpen: (id: number) => void;
  onUp: () => void;
}) {
  const { l10n } = useLocalization();
  const [ref, size] = useSize();
  const arcs = useMemo(() => sunburst(props.tree, (n) => n.size, 2), [props.tree]);
  const d = Math.max(0, Math.min(size.w, size.h) - 8);
  const cx = size.w / 2;
  const cy = size.h / 2;
  const hole = d * 0.18;
  const ring = (d / 2 - hole) / 2;
  // Colour of the top-level slice each arc belongs to.
  const top = new Map<number, string>();
  props.tree.children.forEach((c, i) => top.set(c.id, colorOf(c, i)));
  let current = "";
  return (
    <div className="sb" ref={ref}>
      {d > 0 && (
        <svg width={size.w} height={size.h} role="img" aria-label={l10n.getString("dm-view-sunburst")}>
          <circle
            cx={cx}
            cy={cy}
            r={hole - 2}
            className="sb-center"
            onClick={props.onUp}
            role="button"
            aria-label={l10n.getString("dm-up")}
          />
          <text x={cx} y={cy + 5} textAnchor="middle" className="sb-center-text" pointerEvents="none">
            {props.bytes(props.tree.size)}
          </text>
          {arcs.map((a) => {
            if (a.depth === 1) current = top.get(a.item.id) ?? PALETTE[0];
            const color = a.item.kind === "file" ? extColor(extOf(a.item.name)) : a.item.kind === "others" ? "var(--border)" : current;
            const r0 = hole + (a.depth - 1) * ring;
            const label = a.item.kind === "others" ? l10n.getString("dm-others", { count: a.item.files }) : a.item.name;
            return (
              <path
                key={a.item.id}
                d={arcPath(cx, cy, r0, r0 + ring - 1.5, a.start, a.end)}
                fill={color}
                fillOpacity={a.depth === 1 ? 0.95 : 0.7}
                className="sb-arc"
                data-selected={props.selected === a.item.id}
                onClick={() => props.onSelect(a.item)}
                onDoubleClick={() => a.item.kind === "dir" && props.onOpen(a.item.id)}
              >
                <title>{`${label}\n${props.bytes(a.item.size)}`}</title>
              </path>
            );
          })}
        </svg>
      )}
    </div>
  );
}

// ----- selection and lists -----------------------------------------------------------

function ActionBar(props: {
  selection: Selection | null;
  bytes: (n: number) => string;
  onReveal: (s: Selection) => void;
  onRecycle: (s: Selection) => void;
  onOpen: (s: Selection) => void;
}) {
  const { l10n } = useLocalization();
  const s = props.selection;
  if (!s) return <div className="dm-actions dm-actions-empty">{l10n.getString("dm-select-hint")}</div>;
  return (
    <div className="dm-actions" aria-live="polite">
      <div className="dm-actions-text">
        <strong>
          <bdi>{s.label}</bdi>
        </strong>
        <span>{props.bytes(s.size)}</span>
      </div>
      {s.kind === "dir" && s.node !== undefined && <Button onClick={() => props.onOpen(s)}>{l10n.getString("dm-open")}</Button>}
      <Button onClick={() => props.onReveal(s)} disabled={!s.target}>
        {l10n.getString("dm-reveal")}
      </Button>
      <button type="button" className="btn btn-danger" onClick={() => props.onRecycle(s)} disabled={!s.target}>
        {l10n.getString("dm-recycle")}
      </button>
    </div>
  );
}

type Tab = "dirs" | "files" | "types";
type SortBy = "size" | "name" | "count";

function ListsPanel(props: {
  lists: Lists;
  lang: Lang;
  bytes: (n: number) => string;
  onOpenDir: (d: DirRow) => void;
  onSelectDir: (d: DirRow) => void;
  onSelectFile: (f: FileRow) => void;
  selectedPath?: string;
}) {
  const { l10n } = useLocalization();
  const [tab, setTab] = useState<Tab>("dirs");
  const [sort, setSort] = useState<{ by: SortBy; desc: boolean }>({ by: "size", desc: true });
  const sorted = <T,>(rows: T[], name: (r: T) => string, size: (r: T) => number, count: (r: T) => number) => {
    const k = sort.by === "size" ? size : sort.by === "count" ? count : null;
    const out = [...rows].sort((a, b) => (k ? k(a) - k(b) : name(a).localeCompare(name(b), props.lang)));
    return sort.desc ? out.reverse() : out;
  };
  const header = (by: SortBy, label: string) => (
    <th aria-sort={sort.by === by ? (sort.desc ? "descending" : "ascending") : "none"}>
      <button
        type="button"
        className="th-btn"
        onClick={() => setSort((s) => ({ by, desc: s.by === by ? !s.desc : by !== "name" }))}
      >
        {label}
        {sort.by === by && <span aria-hidden>{sort.desc ? " ▾" : " ▴"}</span>}
      </button>
    </th>
  );
  const maxDir = props.lists.dirs[0]?.size ?? 1;
  const maxFile = props.lists.files[0]?.size ?? 1;
  const maxExt = props.lists.extensions[0]?.size ?? 1;
  const bar = (v: number, max: number) => (
    <span className="dm-bar" aria-hidden>
      <span style={{ inlineSize: `${Math.max(2, (v / Math.max(1, max)) * 100)}%` }} />
    </span>
  );
  return (
    <aside className="dm-lists">
      <div className="dm-tabs" role="tablist">
        {(["dirs", "files", "types"] as Tab[]).map((t) => (
          <button key={t} type="button" role="tab" aria-selected={tab === t} className="dm-tab" onClick={() => setTab(t)}>
            {l10n.getString(`dm-tab-${t}`)}
          </button>
        ))}
      </div>
      <div className="dm-table-wrap" role="tabpanel">
        <table className="util-table">
          <thead>
            <tr>
              {header("name", l10n.getString(tab === "types" ? "dm-col-type" : "dm-col-name"))}
              {header("size", l10n.getString("dm-col-size"))}
              {tab !== "files" && header("count", l10n.getString("dm-col-files"))}
            </tr>
          </thead>
          <tbody>
            {tab === "dirs" &&
              sorted(props.lists.dirs, (d) => d.name, (d) => d.size, (d) => d.files).map((d) => (
                <tr
                  key={d.id}
                  data-selected={props.selectedPath === d.path}
                  onClick={() => props.onSelectDir(d)}
                  onDoubleClick={() => props.onOpenDir(d)}
                >
                  <td className="cell-path" title={d.path}>
                    <bdi>{d.name}</bdi>
                    <span className="cell-sub" dir="ltr">
                      {d.path}
                    </span>
                  </td>
                  <td className="cell-num">
                    {props.bytes(d.size)}
                    {bar(d.size, maxDir)}
                  </td>
                  <td className="cell-num">{formatNumber(d.files, props.lang)}</td>
                </tr>
              ))}
            {tab === "files" &&
              sorted(props.lists.files, (f) => f.name, (f) => f.size, () => 1).map((f) => (
                <tr key={f.path} data-selected={props.selectedPath === f.path} onClick={() => props.onSelectFile(f)}>
                  <td className="cell-path" title={f.path}>
                    <bdi>{f.name}</bdi>
                    <span className="cell-sub" dir="ltr">
                      {f.path}
                    </span>
                  </td>
                  <td className="cell-num">
                    {props.bytes(f.size)}
                    {bar(f.size, maxFile)}
                  </td>
                </tr>
              ))}
            {tab === "types" &&
              sorted(props.lists.extensions, (e) => e.ext, (e) => e.size, (e) => e.files).map((e: ExtRow) => (
                <tr key={e.ext}>
                  <td>
                    <span className="dm-swatch" style={{ background: extColor(e.ext) }} aria-hidden />
                    <bdi dir="ltr">{e.ext ? `.${e.ext}` : l10n.getString("dm-no-extension")}</bdi>
                  </td>
                  <td className="cell-num">
                    {props.bytes(e.size)}
                    {bar(e.size, maxExt)}
                  </td>
                  <td className="cell-num">{formatNumber(e.files, props.lang)}</td>
                </tr>
              ))}
          </tbody>
        </table>
      </div>
    </aside>
  );
}
