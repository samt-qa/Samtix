// Performance bar ("شريط الأداء"): a small always-on-top strip with live
// CPU, memory, network, GPU and disk load. Readings come from Rust every
// refresh (`pb-sample`); switches changed in Settings arrive as
// `pb-settings`. Drag it anywhere; it fits its window to its content.

import { LocalizationProvider, useLocalization } from "@fluent/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { Lang } from "../../api";
import { utilApi, type BarSample, type PbStartup } from "../api";
import { useDocument } from "../shared";

export function PerfBarApp({ startup }: { startup: PbStartup }) {
  const { lang, l10n } = useDocument(startup, "pb-window-title");
  return (
    <LocalizationProvider l10n={l10n}>
      <PerfBar startup={startup} lang={lang} />
    </LocalizationProvider>
  );
}

type Metric = "cpu" | "memory" | "network" | "gpu" | "disk";
const METRICS: Metric[] = ["cpu", "memory", "network", "gpu", "disk"];

function on(settings: Record<string, unknown>, m: Metric): boolean {
  const v = settings[`bar_${m}`];
  return typeof v === "boolean" ? v : m !== "disk";
}

function PerfBar({ startup }: { startup: PbStartup; lang: Lang }) {
  const { l10n } = useLocalization();
  const t = (id: string, args?: Record<string, string | number>) => l10n.getString(id, args);
  const [settings, setSettings] = useState(startup.settings);
  const [s, setS] = useState<BarSample | null>(null);
  const bar = useRef<HTMLDivElement>(null);

  useEffect(() => {
    const offs = [utilApi.onPbSample(setS), utilApi.onPbSettings(setSettings)];
    return () => offs.forEach((o) => o.then((f) => f()).catch(() => {}));
  }, []);

  // Fit the window to the bar (plus room for its shadow).
  useLayoutEffect(() => {
    const el = bar.current;
    if (!el) return;
    const fit = () => {
      const r = el.getBoundingClientRect();
      utilApi.pbResize(Math.ceil(r.width) + 4, Math.ceil(r.height) + 4).catch(() => {});
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    return () => ro.disconnect();
  }, []);

  // Latin digits in both languages: the values change every second and
  // must read at a glance, like Task Manager's.
  const fmt = (n: number, digits = 0) =>
    new Intl.NumberFormat("en-US", {
      minimumFractionDigits: digits,
      maximumFractionDigits: digits,
    }).format(n);
  const pct = (v: number | null | undefined) => (v == null ? "–" : `${Math.round(v)}%`);
  const bits = (bytesPerSec: number | null | undefined) => {
    if (bytesPerSec == null) return "–";
    const b = bytesPerSec * 8;
    if (b >= 1e9) return t("pb-gbps", { value: fmt(b / 1e9, 1) });
    if (b >= 1e6) return t("pb-mbps", { value: fmt(b / 1e6, 1) });
    return t("pb-kbps", { value: fmt(b / 1e3, 1) });
  };
  const labels = settings.bar_labels !== false;
  const memPct = s && s.mem_total > 0 ? (s.mem_used / s.mem_total) * 100 : null;

  const items: Record<Metric, { icon: ReactNode; value: string; label: string; title: string; level: number | null }> = {
    cpu: { icon: <CpuIcon />, value: pct(s?.cpu), label: t("pb-cpu"), title: t("pb-cpu"), level: s?.cpu ?? null },
    memory: {
      icon: <MemoryIcon />,
      value: pct(memPct),
      label: t("pb-memory"),
      title: s
        ? t("pb-memory-detail", {
            used: fmt(s.mem_used / 1024 ** 3, 1),
            total: fmt(s.mem_total / 1024 ** 3, 0),
          })
        : t("pb-memory"),
      level: memPct,
    },
    network: {
      icon: <NetworkIcon />,
      value: bits(s?.net_rx),
      label: labels ? t("pb-upload", { value: bits(s?.net_tx) }) : "",
      title: `${t("pb-download")}: ${bits(s?.net_rx)} · ${t("pb-upload-title")}: ${bits(s?.net_tx)}`,
      level: null,
    },
    gpu: { icon: <GpuIcon />, value: pct(s?.gpu), label: t("pb-gpu"), title: t("pb-gpu"), level: s?.gpu ?? null },
    disk: { icon: <DiskIcon />, value: pct(s?.disk), label: t("pb-disk"), title: t("pb-disk"), level: s?.disk ?? null },
  };
  const shown = METRICS.filter((m) => on(settings, m));

  return (
    <div
      ref={bar}
      className="pb-bar"
      data-labels={labels}
      onMouseDown={(e) => {
        if (e.button === 0 && !(e.target as HTMLElement).closest("button")) utilApi.startDragging().catch(() => {});
      }}
    >
      {shown.length === 0 && <span className="pb-empty">{t("pb-nothing")}</span>}
      {shown.map((m) => {
        const it = items[m];
        const hot = it.level != null && it.level >= 90 ? "high" : it.level != null && it.level >= 70 ? "mid" : "low";
        return (
          <div key={m} className="pb-item" title={it.title} data-level={hot}>
            <span className="pb-icon">{it.icon}</span>
            <span className="pb-text">
              <span className="pb-value" dir="ltr">
                {it.value}
              </span>
              {labels && it.label && (
                <span className="pb-label" dir="auto">
                  {it.label}
                </span>
              )}
            </span>
          </div>
        );
      })}
      <button type="button" className="pb-close" aria-label={t("pb-close")} onClick={() => utilApi.close().catch(() => {})}>
        <svg viewBox="0 0 24 24" width="12" height="12" aria-hidden>
          <path d="M6 6l12 12M18 6 6 18" stroke="currentColor" strokeWidth="2" strokeLinecap="round" />
        </svg>
      </button>
    </div>
  );
}

const ICON = {
  width: 22,
  height: 22,
  viewBox: "0 0 24 24",
  fill: "none",
  stroke: "currentColor",
  strokeWidth: 1.6,
  strokeLinecap: "round" as const,
  strokeLinejoin: "round" as const,
  "aria-hidden": true,
};

function CpuIcon() {
  return (
    <svg {...ICON}>
      <rect x="4" y="4" width="16" height="16" rx="2" />
      <path d="M7.5 13h2l1.5-3.5 2 6 1.5-2.5h2" />
    </svg>
  );
}

function MemoryIcon() {
  return (
    <svg {...ICON}>
      <rect x="2.5" y="7" width="19" height="9" rx="1" />
      <path d="M6 10v3M10 10v3M14 10v3M18 10v3M5 16v2.5M9 16v2.5M15 16v2.5M19 16v2.5" />
    </svg>
  );
}

function NetworkIcon() {
  return (
    <svg {...ICON}>
      <path d="M12 13v8M9.5 21h5" />
      <circle cx="12" cy="11" r="1.6" />
      <path d="M8.5 7.5a5 5 0 0 0 0 7M15.5 7.5a5 5 0 0 1 0 7M5.5 4.5a9 9 0 0 0 0 13M18.5 4.5a9 9 0 0 1 0 13" />
    </svg>
  );
}

function GpuIcon() {
  return (
    <svg {...ICON}>
      <rect x="5" y="5" width="14" height="14" rx="1.5" />
      <path d="M9 2.5V5M15 2.5V5M9 19v2.5M15 19v2.5M2.5 9H5M2.5 15H5M19 9h2.5M19 15h2.5" />
      <path d="M9 9h6v6H9z" />
    </svg>
  );
}

function DiskIcon() {
  return (
    <svg {...ICON}>
      <rect x="3.5" y="5" width="17" height="14" rx="2" />
      <circle cx="12" cy="12" r="3.5" />
      <path d="M12 12h.01M17 8h.01" />
    </svg>
  );
}
