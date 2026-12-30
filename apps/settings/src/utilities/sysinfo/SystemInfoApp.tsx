// System Info ("معلومات الجهاز"): the device's details in one window, like
// CPU-Z: an overview, then processor, memory, board and firmware, graphics,
// storage and network. Data comes from `apps/utilities-ui/src/sysinfo.ps1`
// (read-only queries). Serial numbers stay hidden until the user shows them,
// and "Copy report" puts everything on the clipboard as plain text.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { Fragment, useEffect, useState, type ReactNode } from "react";
import type { Lang } from "../../api";
import { utilApi, type DeviceInfo, type Sensors, type SiStartup } from "../api";
import { formatBytes, formatNumber, useDocument } from "../shared";

export function SystemInfoApp({ startup }: { startup: SiStartup }) {
  const { lang, l10n } = useDocument(startup, "si-window-title");
  return (
    <LocalizationProvider l10n={l10n}>
      <SystemInfo startup={startup} lang={lang} />
    </LocalizationProvider>
  );
}

type Tab = "overview" | "cpu" | "memory" | "board" | "gpu" | "storage" | "network";
const TABS: Tab[] = ["overview", "cpu", "memory", "board", "gpu", "storage", "network"];

type Obj = Record<string, unknown>;
const obj = (v: unknown): Obj => (v && typeof v === "object" && !Array.isArray(v) ? (v as Obj) : {});
const list = (v: unknown): Obj[] => (Array.isArray(v) ? v.map(obj) : v && typeof v === "object" ? [obj(v)] : []);
const str = (v: unknown): string => (typeof v === "string" ? v.trim() : typeof v === "number" ? String(v) : "");
const num = (v: unknown): number => (typeof v === "number" && Number.isFinite(v) ? v : 0);
const strs = (v: unknown): string[] => (Array.isArray(v) ? v.map(str).filter(Boolean) : str(v) ? [str(v)] : []);

/** One labelled value; empty values are left out. */
interface Field {
  id: string;
  value: string;
  secret?: boolean;
  mono?: boolean;
}

interface Section {
  title: string;
  fields: Field[];
}

/** Technical values use Latin digits and units in both languages, like a
 *  spec sheet (32 GB, 3.40 GHz, DDR5-5600). */
function useFormat(_lang: Lang) {
  const { l10n } = useLocalization();
  const t = (id: string, args?: Record<string, string | number>) => l10n.getString(id, args);
  const bytes = (n: number) => (n > 0 ? formatBytes(n, "en", (u) => u) : "");
  const n = (v: number) => formatNumber(v, "en");
  const ghz = (mhz: number) =>
    mhz > 0
      ? t("si-ghz", {
          value: new Intl.NumberFormat("en-US", { minimumFractionDigits: 2, maximumFractionDigits: 2 }).format(mhz / 1000),
        })
      : "";
  const linkSpeed = (bps: number) => {
    if (bps <= 0) return "";
    if (bps >= 1e9) return t("si-gbps", { value: n(Math.round((bps / 1e9) * 10) / 10) });
    return t("si-mbps", { value: n(Math.round(bps / 1e6)) });
  };
  const yesNo = (v: unknown) => (v === true ? t("si-yes") : v === false ? t("si-no") : "");
  return { t, bytes, n, ghz, linkSpeed, yesNo };
}

function uptime(boot: string, t: (id: string, a?: Record<string, string | number>) => string): string {
  const start = Date.parse(boot);
  if (!Number.isFinite(start)) return "";
  const mins = Math.max(0, Math.floor((Date.now() - start) / 60000));
  const d = Math.floor(mins / 1440);
  const h = Math.floor((mins % 1440) / 60);
  const m = mins % 60;
  return t("si-uptime-value", { days: d, hours: h, minutes: m });
}

function SystemInfo({ startup, lang }: { startup: SiStartup; lang: Lang }) {
  const f = useFormat(lang);
  const { t } = f;
  const [data, setData] = useState<DeviceInfo | null>(null);
  const [error, setError] = useState<string | null>(null);
  const [busy, setBusy] = useState(true);
  const [tab, setTab] = useState<Tab>("overview");
  const [showSerials, setShowSerials] = useState(startup.settings.show_serials === true);
  const [copied, setCopied] = useState(false);

  const load = () => {
    setBusy(true);
    setError(null);
    utilApi
      .siCollect()
      .then((d) => setData(d))
      .catch((e) => setError(String(e)))
      .finally(() => setBusy(false));
  };
  useEffect(load, []);
  const sensors = useSensors(startup.settings.info_sensors !== false, tab);

  const sections = data ? buildSections(data, tab, f, sensors) : [];

  const copyReport = () => {
    if (!data) return;
    const lines: string[] = [t("si-report-title"), ""];
    for (const tb of TABS.filter((x) => x !== "overview")) {
      for (const s of buildSections(data, tb, f, sensors)) {
        lines.push(`[${s.title}]`);
        for (const fl of s.fields) {
          if (!fl.value) continue;
          lines.push(`${t(fl.id)}: ${fl.secret && !showSerials ? "••••" : fl.value}`);
        }
        lines.push("");
      }
    }
    utilApi
      .copyText(lines.join("\n"))
      .then(() => {
        setCopied(true);
        window.setTimeout(() => setCopied(false), 1800);
      })
      .catch(() => {});
  };

  const sys = obj(data?.system);
  const os = obj(data?.os);
  const title = [str(sys.manufacturer), str(sys.model)].filter(Boolean).join(" ");

  return (
    <div className="si-app">
      <header className="si-header">
        <div className="si-title">
          <h1>{title || t("si-window-title")}</h1>
          <p>
            {sys.computer_name || os.name ? (
              <Parts items={[str(sys.computer_name), str(os.name), str(os.version)]} />
            ) : busy ? (
              t("si-loading")
            ) : (
              ""
            )}
          </p>
        </div>
        <div className="si-actions">
          <label className="si-check">
            <input type="checkbox" checked={showSerials} onChange={(e) => setShowSerials(e.target.checked)} />
            <span>{t("si-show-serials")}</span>
          </label>
          <button type="button" className="btn btn-secondary" onClick={load} disabled={busy}>
            {t("si-refresh")}
          </button>
          <button type="button" className="btn btn-primary" onClick={copyReport} disabled={!data}>
            {copied ? t("si-copied") : t("si-copy")}
          </button>
        </div>
      </header>
      <div className="si-body">
        <nav className="si-tabs" role="tablist" aria-label={t("si-window-title")}>
          {TABS.map((x) => (
            <button
              key={x}
              type="button"
              role="tab"
              className="si-tab"
              aria-selected={tab === x}
              onClick={() => setTab(x)}
            >
              <TabIcon tab={x} />
              <span>{t(`si-tab-${x}`)}</span>
            </button>
          ))}
        </nav>
        <main className="si-content" role="tabpanel">
          {busy && !data && (
            <div className="si-state">
              <span className="si-spinner" aria-hidden />
              {t("si-loading")}
            </div>
          )}
          {error && !data && (
            <div className="si-state si-error" role="alert">
              {t("si-failed", { error })}
            </div>
          )}
          {data && tab === "overview" && <Overview data={data} f={f} onOpen={setTab} />}
          {data &&
            tab !== "overview" &&
            sections.map((s, i) => (
              <section key={`${s.title}-${i}`} className="si-card">
                <h2>{s.title}</h2>
                <dl className="si-fields">
                  {s.fields
                    .filter((fl) => fl.value)
                    .map((fl) => (
                      <div key={fl.id} className="si-field">
                        <dt>{t(fl.id)}</dt>
                        <dd dir="auto" data-mono={fl.mono ?? false}>
                          {fl.secret && !showSerials ? <span className="si-masked">••••••••</span> : fl.value}
                        </dd>
                      </div>
                    ))}
                </dl>
              </section>
            ))}
          {data && tab !== "overview" && sections.length === 0 && (
            <div className="si-state">{t("si-none")}</div>
          )}
        </main>
      </div>
    </div>
  );
}

type Fmt = ReturnType<typeof useFormat>;

/** Parts separated by dots, each isolated so mixed scripts keep their order. */
function Parts({ items }: { items: string[] }) {
  const list = items.filter(Boolean);
  return (
    <>
      {list.map((x, i) => (
        <Fragment key={i}>
          {i > 0 && " · "}
          <bdi>{x}</bdi>
        </Fragment>
      ))}
    </>
  );
}

const SENSORS_EVERY_MS = 3000;

/** Temperatures: read once when a tab opens (so the report has them), then
 *  again and again only while the graphics or storage tab is on screen. */
function useSensors(enabled: boolean, tab: Tab): Sensors | null {
  const [sensors, setSensors] = useState<Sensors | null>(null);
  useEffect(() => {
    if (!enabled) return;
    let live = true;
    let reading = false;
    const read = () => {
      if (reading || document.hidden) return;
      reading = true;
      utilApi
        .siSensors()
        .then((s) => live && setSensors(s))
        .catch(() => live && setSensors(null))
        .finally(() => (reading = false));
    };
    read();
    if (tab !== "gpu" && tab !== "storage") return () => void (live = false);
    const timer = window.setInterval(read, SENSORS_EVERY_MS);
    return () => {
      live = false;
      window.clearInterval(timer);
    };
  }, [enabled, tab]);
  return sensors;
}

function buildSections(d: DeviceInfo, tab: Tab, f: Fmt, sensors: Sensors | null): Section[] {
  const { t, bytes, n, ghz, linkSpeed, yesNo } = f;
  const sys = obj(d.system);
  const os = obj(d.os);
  const celsius = (v: number | null | undefined) => (v == null ? "" : t("si-celsius", { value: n(Math.round(v)) }));
  const percent = (v: number | null | undefined) => (v == null ? "" : t("si-percent", { value: n(Math.round(v)) }));
  switch (tab) {
    case "cpu":
      return list(d.cpu).map((c, i, all) => ({
        title: all.length > 1 ? t("si-cpu-n", { n: i + 1 }) : t("si-tab-cpu"),
        fields: [
          { id: "si-name", value: str(c.name) },
          { id: "si-manufacturer", value: str(c.manufacturer) },
          { id: "si-cpu-family", value: str(c.description) },
          { id: "si-cpu-socket", value: str(c.socket) },
          { id: "si-cpu-cores", value: num(c.cores) ? n(num(c.cores)) : "" },
          { id: "si-cpu-threads", value: num(c.threads) ? n(num(c.threads)) : "" },
          { id: "si-cpu-base", value: ghz(num(c.max_mhz)) },
          { id: "si-cpu-l2", value: bytes(num(c.l2_kb) * 1024) },
          { id: "si-cpu-l3", value: bytes(num(c.l3_kb) * 1024) },
          { id: "si-cpu-virtualization", value: yesNo(c.virtualization) },
          { id: "si-cpu-id", value: str(c.id), mono: true },
        ],
      }));
    case "memory": {
      const m = obj(d.memory);
      const mods = list(m.modules);
      return [
        {
          title: t("si-memory-summary"),
          fields: [
            { id: "si-memory-total", value: bytes(num(m.total)) },
            { id: "si-memory-type", value: str(mods[0]?.type) },
            {
              id: "si-memory-slots",
              value: num(m.slots) ? t("si-slots-used", { used: n(mods.length), total: n(num(m.slots)) }) : "",
            },
          ],
        },
        ...mods.map((x) => ({
          title: str(x.slot) || str(x.bank) || t("si-memory-module"),
          fields: [
            { id: "si-capacity", value: bytes(num(x.capacity)) },
            { id: "si-memory-type", value: [str(x.type), str(x.form)].filter(Boolean).join(" ") },
            { id: "si-memory-speed", value: num(x.speed) ? t("si-mts", { value: n(num(x.speed)) }) : "" },
            {
              id: "si-memory-configured",
              value: num(x.configured_speed) ? t("si-mts", { value: n(num(x.configured_speed)) }) : "",
            },
            { id: "si-manufacturer", value: str(x.manufacturer) },
            { id: "si-part", value: str(x.part), mono: true },
            { id: "si-serial", value: str(x.serial), secret: true, mono: true },
          ],
        })),
      ];
    }
    case "board": {
      const b = obj(d.board);
      return [
        {
          title: t("si-device"),
          fields: [
            { id: "si-manufacturer", value: str(sys.manufacturer) },
            { id: "si-model", value: str(sys.model) },
            { id: "si-family", value: str(sys.family) },
            { id: "si-sku", value: str(sys.sku) },
            { id: "si-device-type", value: str(sys.type) ? t(`si-type-${str(sys.type)}`) : "" },
            { id: "si-serial", value: str(sys.serial), secret: true, mono: true },
            { id: "si-uuid", value: str(sys.uuid), secret: true, mono: true },
          ],
        },
        {
          title: t("si-board"),
          fields: [
            { id: "si-manufacturer", value: str(b.manufacturer) },
            { id: "si-model", value: str(b.product) },
            { id: "si-version", value: str(b.version) },
            { id: "si-serial", value: str(b.serial), secret: true, mono: true },
          ],
        },
        {
          title: t("si-firmware"),
          fields: [
            { id: "si-bios-vendor", value: str(b.bios_vendor) },
            { id: "si-bios-version", value: str(b.bios_version) },
            { id: "si-bios-date", value: str(b.bios_date) },
            { id: "si-firmware-type", value: str(b.firmware) },
            { id: "si-secure-boot", value: yesNo(b.secure_boot) },
            { id: "si-tpm", value: str(b.tpm) === "yes" ? t("si-yes") : str(b.tpm) || t("si-no") },
          ],
        },
        {
          title: t("si-os"),
          fields: [
            { id: "si-name", value: str(os.name) },
            { id: "si-version", value: str(os.version) },
            { id: "si-build", value: str(os.build) },
            { id: "si-architecture", value: str(os.architecture) },
            { id: "si-install-date", value: str(os.install_date) },
            { id: "si-uptime", value: uptime(str(os.boot_time), t) },
            { id: "si-computer-name", value: str(sys.computer_name) },
            { id: "si-domain", value: str(sys.domain) },
            { id: "si-product-id", value: str(os.product_id), secret: true, mono: true },
          ],
        },
      ];
    }
    case "gpu":
      return [
        ...list(d.gpu).map((g, i, all) => {
          // Two cards of the same model: pair them in order.
          const nth = all.slice(0, i).filter((x) => str(x.name) === str(g.name)).length;
          const s = sensors?.gpus.filter((x) => x.name === str(g.name))[nth];
          return {
            title: str(g.name) || t("si-tab-gpu"),
            fields: [
              { id: "si-temperature", value: celsius(s?.celsius) },
              { id: "si-fan", value: s?.fan_rpm ? t("si-rpm", { value: n(s.fan_rpm) }) : "" },
              { id: "si-power", value: percent(s?.power_percent) },
              { id: "si-manufacturer", value: str(g.vendor) },
              { id: "si-gpu-memory", value: bytes(num(g.memory)) },
              { id: "si-gpu-driver", value: str(g.driver_version), mono: true },
              { id: "si-gpu-driver-date", value: str(g.driver_date) },
              { id: "si-resolution", value: str(g.resolution) },
              { id: "si-refresh-rate", value: num(g.refresh) > 1 ? t("si-hz", { value: n(num(g.refresh)) }) : "" },
            ],
          };
        }),
        ...list(d.monitors).map((m, i) => ({
          title: t("si-monitor-n", { n: i + 1 }),
          fields: [
            { id: "si-model", value: str(m.name) },
            { id: "si-manufacturer", value: str(m.maker) },
            { id: "si-serial", value: str(m.serial), secret: true, mono: true },
          ],
        })),
      ];
    case "storage":
      return [
        ...list(d.disks).map((x) => {
          const s = sensors?.disks.find((r) => r.index === x.index);
          return {
            title: str(x.model) || t("si-disk"),
            fields: [
              { id: "si-temperature", value: celsius(s?.celsius) },
              { id: "si-life-used", value: percent(s?.life_used) },
              { id: "si-capacity", value: bytes(num(x.size)) },
              { id: "si-media", value: str(x.media) },
              { id: "si-interface", value: str(x.interface) },
              { id: "si-health", value: str(x.health) ? t(`si-health-${str(x.health)}`) : "" },
              { id: "si-partitions", value: num(x.partitions) ? n(num(x.partitions)) : "" },
              { id: "si-firmware-rev", value: str(x.firmware), mono: true },
              { id: "si-serial", value: str(x.serial), secret: true, mono: true },
            ],
          };
        }),
        ...list(d.volumes).map((v) => ({
          title: [str(v.letter), str(v.label)].filter(Boolean).join(" "),
          fields: [
            { id: "si-capacity", value: bytes(num(v.size)) },
            { id: "si-free", value: bytes(num(v.free)) },
            { id: "si-fs", value: str(v.fs) },
          ],
        })),
      ];
    case "network":
      return list(d.network).map((x) => ({
        title: str(x.name) || str(x.adapter),
        fields: [
          { id: "si-adapter", value: str(x.adapter) },
          { id: "si-status", value: t(x.connected === true ? "si-connected" : "si-disconnected") },
          { id: "si-link-speed", value: x.connected === true ? linkSpeed(num(x.speed)) : "" },
          { id: "si-mac", value: str(x.mac), secret: true, mono: true },
          { id: "si-ipv4", value: strs(x.ipv4).join(", "), mono: true },
          { id: "si-ipv6", value: strs(x.ipv6).join(", "), mono: true },
          { id: "si-gateway", value: strs(x.gateway).join(", "), mono: true },
          { id: "si-dns", value: strs(x.dns).join(", "), mono: true },
          { id: "si-dhcp", value: x.connected === true ? yesNo(x.dhcp) : "" },
        ],
      }));
    default:
      return [];
  }
}

function Overview({ data, f, onOpen }: { data: DeviceInfo; f: Fmt; onOpen: (t: Tab) => void }) {
  const { t, bytes, n, ghz } = f;
  const os = obj(data.os);
  const cpu = list(data.cpu)[0] ?? {};
  const mem = obj(data.memory);
  const mods = list(mem.modules);
  const gpus = list(data.gpu);
  const disks = list(data.disks);
  const net = list(data.network).find((x) => x.connected === true);
  const board = obj(data.board);
  const battery = obj(data.battery);
  const storage = disks.reduce((a, x) => a + num(x.size), 0);
  const memSpeed = num(mods[0]?.configured_speed) || num(mods[0]?.speed);

  const cards: { tab: Tab; icon: ReactNode; title: string; main: string; sub: string | string[] }[] = [
    {
      tab: "cpu",
      icon: <TabIcon tab="cpu" />,
      title: t("si-tab-cpu"),
      main: str(cpu.name),
      sub: [
        num(cpu.cores) ? t("si-cores-threads", { cores: n(num(cpu.cores)), threads: n(num(cpu.threads)) }) : "",
        ghz(num(cpu.max_mhz)),
      ]
        .filter(Boolean),
    },
    {
      tab: "memory",
      icon: <TabIcon tab="memory" />,
      title: t("si-tab-memory"),
      main: bytes(num(mem.total)),
      sub: [str(mods[0]?.type), memSpeed ? t("si-mts", { value: n(memSpeed) }) : "", mods.length ? t("si-modules", { count: mods.length }) : ""]
        .filter(Boolean),
    },
    {
      tab: "gpu",
      icon: <TabIcon tab="gpu" />,
      title: t("si-tab-gpu"),
      main: str(gpus[0]?.name),
      sub: [bytes(num(gpus[0]?.memory)), gpus.length > 1 ? t("si-more", { count: gpus.length - 1 }) : ""]
        .filter(Boolean),
    },
    {
      tab: "storage",
      icon: <TabIcon tab="storage" />,
      title: t("si-tab-storage"),
      main: bytes(storage),
      sub: disks.map((x) => [str(x.media), str(x.interface)].filter(Boolean).join(" ")).filter(Boolean).join(" + "),
    },
    {
      tab: "board",
      icon: <TabIcon tab="board" />,
      title: t("si-board"),
      main: [str(board.manufacturer), str(board.product)].filter(Boolean).join(" "),
      sub: [str(board.bios_version) && `BIOS ${str(board.bios_version)}`, str(board.firmware), str(board.tpm) && `TPM ${str(board.tpm)}`]
        .filter(Boolean),
    },
    {
      tab: "network",
      icon: <TabIcon tab="network" />,
      title: t("si-tab-network"),
      main: net ? str(net.name) || str(net.adapter) : t("si-disconnected"),
      sub: net ? strs(net.ipv4).join(", ") : "",
    },
  ];

  return (
    <>
      <section className="si-os">
        <div className="si-os-icon" aria-hidden>
          <svg viewBox="0 0 24 24" width="30" height="30">
            <path fill="currentColor" d="M3 3h8.5v8.5H3zM12.5 3H21v8.5h-8.5zM3 12.5h8.5V21H3zM12.5 12.5H21V21h-8.5z" />
          </svg>
        </div>
        <div>
          <strong>{str(os.name)}</strong>
          <span>
            <Parts items={[str(os.version), str(os.build) && t("si-build-n", { build: str(os.build) }), str(os.architecture)]} />
          </span>
          <span>{uptime(str(os.boot_time), t) && t("si-up-for", { time: uptime(str(os.boot_time), t) })}</span>
        </div>
        {num(battery.charge) > 0 && (
          <div className="si-battery">
            <span>{t("si-battery")}</span>
            <strong dir="ltr">{`${n(num(battery.charge))}%`}</strong>
          </div>
        )}
      </section>
      <div className="si-overview">
        {cards
          .filter((c) => c.main)
          .map((c) => (
            <button key={c.tab} type="button" className="si-ov-card" onClick={() => onOpen(c.tab)}>
              <span className="si-ov-icon">{c.icon}</span>
              <span className="si-ov-title">{c.title}</span>
              <strong className="si-ov-main" dir="auto">
                {c.main}
              </strong>
              {c.sub.length > 0 && (
                <span className="si-ov-sub">
                  <Parts items={Array.isArray(c.sub) ? c.sub : [c.sub]} />
                </span>
              )}
            </button>
          ))}
      </div>
    </>
  );
}

const ICON = {
  width: 18,
  height: 18,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.7,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

function TabIcon({ tab }: { tab: Tab }) {
  switch (tab) {
    case "overview":
      return (
        <svg {...ICON}>
          <rect x="3.5" y="4" width="17" height="12" rx="1.5" />
          <path d="M9 20h6M12 16v4" />
        </svg>
      );
    case "cpu":
      return (
        <svg {...ICON}>
          <rect x="6" y="6" width="12" height="12" rx="1.5" />
          <rect x="9.5" y="9.5" width="5" height="5" rx="0.5" />
          <path d="M9 2.5V6M15 2.5V6M9 18v3.5M15 18v3.5M2.5 9H6M2.5 15H6M18 9h3.5M18 15h3.5" />
        </svg>
      );
    case "memory":
      return (
        <svg {...ICON}>
          <rect x="2.5" y="7" width="19" height="9" rx="1" />
          <path d="M6 10v3M10 10v3M14 10v3M18 10v3M5 16v2.5M9 16v2.5M15 16v2.5M19 16v2.5" />
        </svg>
      );
    case "board":
      return (
        <svg {...ICON}>
          <rect x="3.5" y="3.5" width="17" height="17" rx="1.5" />
          <rect x="7" y="7" width="5" height="5" rx="0.5" />
          <path d="M15 7h2.5M15 10h2.5M7 15.5h10.5M12 12v3.5" />
        </svg>
      );
    case "gpu":
      return (
        <svg {...ICON}>
          <rect x="2.5" y="6" width="19" height="11" rx="1.5" />
          <circle cx="9" cy="11.5" r="3" />
          <path d="M15 9.5h3.5M15 13.5h3.5M5 17v2.5M8 17v2.5" />
        </svg>
      );
    case "storage":
      return (
        <svg {...ICON}>
          <rect x="3.5" y="4" width="17" height="7" rx="1.5" />
          <rect x="3.5" y="13" width="17" height="7" rx="1.5" />
          <path d="M7 7.5h.01M7 16.5h.01M11 7.5h6M11 16.5h6" />
        </svg>
      );
    case "network":
      return (
        <svg {...ICON}>
          <circle cx="12" cy="12" r="9" />
          <path d="M3 12h18M12 3c2.5 2.6 3.8 5.6 3.8 9s-1.3 6.4-3.8 9c-2.5-2.6-3.8-5.6-3.8-9S9.5 5.6 12 3z" />
        </svg>
      );
  }
}
