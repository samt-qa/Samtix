// Port Inspector ("من يحتل هذا المنفذ؟"): every TCP/UDP socket (IPv4 and
// IPv6) with the owning process. Type a port to find who holds it; end that
// process after confirming (with a stronger warning for system processes).
// Without admin rights some processes cannot be named or ended: the window
// says so and offers to restart as administrator (a UAC prompt the user
// answers; Samtix never elevates silently).

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { useCallback, useEffect, useRef, useState } from "react";
import type { Lang } from "../../api";
import { Button, Switch } from "../../components/Controls";
import { PortIcon, WarningIcon } from "../../components/Icons";
import { utilApi, type PiStartup, type PortFilter, type PortRow, type SortKey } from "../api";
import { formatNumber, useConfirm, useDocument } from "../shared";

export function PortsApp({ startup }: { startup: PiStartup }) {
  const { lang, l10n } = useDocument(startup, "pi-window-title");
  return (
    <LocalizationProvider l10n={l10n}>
      <Ports startup={startup} lang={lang} />
    </LocalizationProvider>
  );
}

const bool = (v: unknown, d: boolean) => (typeof v === "boolean" ? v : d);

function Ports({ startup, lang }: { startup: PiStartup; lang: Lang }) {
  const { l10n } = useLocalization();
  const s = startup.settings;
  const [filter, setFilter] = useState<PortFilter>({
    query: "",
    tcp: bool(s.show_tcp, true),
    udp: bool(s.show_udp, true),
    listening_only: bool(s.listening_only, false),
  });
  const [sort, setSort] = useState<{ key: SortKey; desc: boolean }>({ key: "local_port", desc: false });
  const [rows, setRows] = useState<PortRow[]>([]);
  const [total, setTotal] = useState(0);
  const [auto, setAuto] = useState(bool(s.auto_refresh, true));
  const seconds = Math.min(60, Math.max(1, typeof s.refresh_seconds === "number" ? s.refresh_seconds : 3));
  const [message, setMessage] = useState<{ text: string; admin?: boolean } | null>(null);
  const [loaded, setLoaded] = useState(false);
  const [dialog, confirm] = useConfirm();
  const busy = useRef(false);

  const load = useCallback(async () => {
    if (busy.current) return;
    busy.current = true;
    try {
      const l = await utilApi.piList(filter, sort.key, sort.desc);
      setRows(l.rows);
      setTotal(l.total);
      setLoaded(true);
    } catch (e) {
      setMessage({ text: String(e) });
    } finally {
      busy.current = false;
    }
  }, [filter, sort]);

  useEffect(() => {
    load();
  }, [load]);

  // Refresh only while the window is visible.
  useEffect(() => {
    if (!auto) return;
    const id = window.setInterval(() => {
      if (document.visibilityState === "visible") load();
    }, seconds * 1000);
    return () => window.clearInterval(id);
  }, [auto, seconds, load]);

  const end = async (r: PortRow) => {
    const system = r.risk !== "normal";
    const ok = await confirm({
      title: l10n.getString("pi-kill-title"),
      body: (
        <>
          <p>{l10n.getString("pi-kill-body", { name: r.process || "?", pid: formatNumber(r.pid, lang) })}</p>
          {r.exe && (
            <p className="util-dialog-path" dir="ltr">
              {r.exe}
            </p>
          )}
          {system && (
            <p className="util-warning">
              <WarningIcon size={16} />
              <span>{l10n.getString("pi-kill-system-warning")}</span>
            </p>
          )}
          <p className="util-muted">{l10n.getString("pi-kill-unsaved")}</p>
        </>
      ),
      confirm: l10n.getString("pi-kill"),
      danger: true,
    });
    if (!ok) return;
    try {
      const res = await utilApi.piKill(r.pid, r.process);
      switch (res.status) {
        case "ended":
          setMessage({ text: l10n.getString("pi-killed", { name: r.process, pid: formatNumber(r.pid, lang) }) });
          break;
        case "access_denied":
          setMessage({ text: l10n.getString(startup.can_elevate ? "pi-kill-denied" : "pi-kill-denied-store"),
            admin: startup.can_elevate && !res.elevated,
          });
          break;
        case "not_found":
          setMessage({ text: l10n.getString("pi-kill-gone") });
          break;
        case "refused":
          setMessage({ text: l10n.getString("pi-kill-refused") });
          break;
        case "failed":
          setMessage({ text: l10n.getString("pi-kill-failed", { error: res.error }) });
          break;
      }
    } catch (e) {
      setMessage({ text: String(e) });
    }
    load();
  };

  const restartAdmin = async () => {
    try {
      const ok = await utilApi.piRestartElevated();
      if (!ok) setMessage({ text: l10n.getString("pi-admin-declined") });
    } catch (e) {
      setMessage({ text: String(e) });
    }
  };

  const unnamed = rows.some((r) => !r.process);

  const header = (key: SortKey, id: string, className?: string) => (
    <th className={className} aria-sort={sort.key === key ? (sort.desc ? "descending" : "ascending") : "none"}>
      <button
        type="button"
        className="th-btn"
        onClick={() => setSort((p) => ({ key, desc: p.key === key ? !p.desc : false }))}
      >
        {l10n.getString(id)}
        {sort.key === key && <span aria-hidden>{sort.desc ? " ▾" : " ▴"}</span>}
      </button>
    </th>
  );

  return (
    <div className="util-app pi-app">
      <header className="util-header">
        <span className="util-header-icon">
          <PortIcon size={20} />
        </span>
        <h1 className="util-title">{l10n.getString("pi-window-title")}</h1>
        <div className="util-header-actions">
          {startup.elevated ? (
            <span className="dm-badge">{l10n.getString("pi-admin-badge")}</span>
          ) : !startup.can_elevate ? null : (
            <Button variant="ghost" onClick={restartAdmin} title={l10n.getString("pi-admin-hint")}>
              {l10n.getString("pi-restart-admin")}
            </Button>
          )}
          <Button onClick={load}>{l10n.getString("pi-refresh")}</Button>
        </div>
      </header>

      <div className="pi-toolbar">
        <input
          type="search"
          className="pi-search"
          dir="ltr"
          autoFocus
          placeholder={l10n.getString("pi-search-placeholder")}
          aria-label={l10n.getString("pi-search-label")}
          value={filter.query}
          onChange={(e) => setFilter((f) => ({ ...f, query: e.target.value }))}
        />
        <label className="pi-check">
          <input type="checkbox" checked={filter.tcp} onChange={(e) => setFilter((f) => ({ ...f, tcp: e.target.checked }))} />
          TCP
        </label>
        <label className="pi-check">
          <input type="checkbox" checked={filter.udp} onChange={(e) => setFilter((f) => ({ ...f, udp: e.target.checked }))} />
          UDP
        </label>
        <label className="pi-check">
          <input
            type="checkbox"
            checked={filter.listening_only}
            onChange={(e) => setFilter((f) => ({ ...f, listening_only: e.target.checked }))}
          />
          {l10n.getString("pi-listening-only")}
        </label>
        <span className="pi-auto">
          <span>{l10n.getString("pi-auto-refresh", { seconds: formatNumber(seconds, lang) })}</span>
          <Switch checked={auto} onChange={setAuto} label={l10n.getString("pi-auto-refresh", { seconds })} />
        </span>
      </div>

      {message && (
        <div className="util-message" role="status">
          <span>{message.text}</span>
          {message.admin && (
            <Button variant="primary" onClick={restartAdmin}>
              {l10n.getString("pi-restart-admin")}
            </Button>
          )}
          <button type="button" className="icon-btn" aria-label={l10n.getString("util-dismiss")} onClick={() => setMessage(null)}>
            ×
          </button>
        </div>
      )}

      <div className="pi-table-wrap">
        <table className="util-table pi-table">
          <thead>
            <tr>
              {header("protocol", "pi-col-protocol")}
              {header("local_port", "pi-col-local")}
              {header("remote", "pi-col-remote")}
              {header("state", "pi-col-state")}
              {header("process", "pi-col-process")}
              {header("pid", "pi-col-pid", "cell-num")}
              <th>
                <span className="visually-hidden">{l10n.getString("pi-col-actions")}</span>
              </th>
            </tr>
          </thead>
          <tbody>
            {rows.map((r) => (
              <tr key={`${r.protocol}-${r.local}-${r.remote}-${r.pid}`} data-risk={r.risk}>
                <td>
                  <span className="pi-proto" dir="ltr">
                    {r.protocol.toUpperCase()}
                    {r.ipv6 ? "6" : ""}
                  </span>
                </td>
                <td className="cell-mono" dir="ltr">
                  {r.local}
                </td>
                <td className="cell-mono" dir="ltr">
                  {r.remote || "—"}
                </td>
                <td>{r.state ? l10n.getString(`pi-state-${r.state}`) : "—"}</td>
                <td className="cell-path" title={r.exe || undefined}>
                  <span className="cell-line">
                    <bdi>{r.process || l10n.getString("pi-unknown-process")}</bdi>
                    {r.risk !== "normal" && <span className="pi-system">{l10n.getString("pi-system")}</span>}
                  </span>
                  {r.exe && (
                    <span className="cell-sub" dir="ltr">
                      {r.exe}
                    </span>
                  )}
                </td>
                <td className="cell-num cell-mono" dir="ltr">
                  {r.pid}
                </td>
                <td className="cell-actions">
                  {r.pid > 4 && r.risk !== "critical" && (
                    <button type="button" className="btn btn-danger btn-small" onClick={() => end(r)}>
                      {l10n.getString("pi-kill")}
                    </button>
                  )}
                </td>
              </tr>
            ))}
          </tbody>
        </table>
        {loaded && rows.length === 0 && (
          <p className="dm-empty">
            {filter.query ? l10n.getString("pi-no-match", { query: filter.query }) : l10n.getString("pi-empty")}
          </p>
        )}
      </div>

      <footer className="util-footer">
        <span>{l10n.getString("pi-count", { shown: formatNumber(rows.length, lang), total: formatNumber(total, lang) })}</span>
        {!startup.elevated && unnamed && <span className="util-muted">{l10n.getString("pi-limited")}</span>}
      </footer>
      {dialog}
    </div>
  );
}
