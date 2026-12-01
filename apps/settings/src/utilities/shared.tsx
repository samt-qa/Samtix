// Shared by the utility windows: Fluent bundles (`common.ftl` +
// `utilities.ftl`), language/direction/theme on the document, number and
// size formatting in the app's digits, and a small confirmation dialog.

import { FluentBundle, FluentResource } from "@fluent/bundle";
import { ReactLocalization, useLocalization } from "@fluent/react";
import { useEffect, useLayoutEffect, useRef, useState, type ReactNode } from "react";
import type { Lang, Theme } from "../api";
import { Button } from "../components/Controls";
import { direction, normalizeLang } from "../i18n";
import { utilApi, type Common } from "./api";

const sources = import.meta.glob("../../../../locales/*/{common,utilities}.ftl", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

function bundle(lang: Lang): FluentBundle {
  const b = new FluentBundle(lang);
  for (const [path, text] of Object.entries(sources)) {
    if (!path.includes(`/locales/${lang}/`)) continue;
    const errors = b.addResource(new FluentResource(text));
    if (errors.length && import.meta.env.DEV) console.error(path, errors);
  }
  return b;
}

const cache = new Map<Lang, ReactLocalization>();

/** Localization for `lang`, falling back to English for missing ids. */
export function utilLocalization(lang: Lang): ReactLocalization {
  let l10n = cache.get(lang);
  if (!l10n) {
    const bundles = lang === "en" ? [bundle("en")] : [bundle(lang), bundle("en")];
    l10n = new ReactLocalization(bundles);
    cache.set(lang, l10n);
  }
  return l10n;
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

/** Apply language, direction and theme to the document; returns the language. */
export function useDocument(common: Common, titleId: string): { lang: Lang; l10n: ReactLocalization } {
  const lang = normalizeLang(common.language);
  const l10n = utilLocalization(lang);
  const systemDark = useSystemDark();
  const theme: Theme = common.theme;
  const resolved = theme === "system" ? (systemDark ? "dark" : "light") : theme;
  useLayoutEffect(() => {
    const root = document.documentElement;
    root.lang = lang;
    root.dir = direction(lang);
    root.dataset.theme = resolved;
  }, [lang, resolved]);
  useEffect(() => {
    utilApi.setWindowTheme(theme).catch(() => {});
  }, [theme]);
  useEffect(() => {
    utilApi.setTitle(l10n.getString(titleId)).catch(() => {});
  }, [l10n, titleId]);
  return { lang, l10n };
}

/** Render, then show the hidden window once the themed page has painted. */
export async function mount(render: () => Promise<ReactNode>, root: HTMLElement) {
  const { createRoot } = await import("react-dom/client");
  try {
    createRoot(root).render(await render());
  } finally {
    requestAnimationFrame(() => requestAnimationFrame(() => utilApi.showWindow().catch(() => {})));
  }
}

// ----- numbers ----------------------------------------------------------------

const ARABIC_DIGITS = "٠١٢٣٤٥٦٧٨٩";

/** Latin digits → Arabic-Indic for Arabic, untouched otherwise. */
export function digits(text: string, lang: Lang): string {
  return lang === "ar" ? text.replace(/[0-9]/g, (d) => ARABIC_DIGITS[Number(d)] ?? d) : text;
}

export function formatNumber(n: number, lang: Lang): string {
  return new Intl.NumberFormat(lang === "ar" ? "ar-EG" : "en-US").format(n);
}

const UNITS = ["B", "KB", "MB", "GB", "TB"] as const;

/** 1536 → "1.5 KB" (binary units, the way Explorer counts). Unit names
 *  come from Fluent so Arabic shows "ك.ب" etc. */
export function formatBytes(bytes: number, lang: Lang, unit: (u: string) => string): string {
  let v = Math.max(0, bytes);
  let i = 0;
  while (v >= 1024 && i < UNITS.length - 1) {
    v /= 1024;
    i++;
  }
  const fmt = new Intl.NumberFormat(lang === "ar" ? "ar-EG" : "en-US", {
    maximumFractionDigits: i === 0 ? 0 : v < 10 ? 1 : 0,
  });
  return `${fmt.format(v)} ${unit(UNITS[i])}`;
}

/** formatBytes with the window's Fluent unit names. */
export function useBytes(lang: Lang): (n: number) => string {
  const { l10n } = useLocalization();
  return (n) => formatBytes(n, lang, (u) => l10n.getString(`util-unit-${u.toLowerCase()}`));
}

// ----- confirm dialog -----------------------------------------------------------

export interface ConfirmRequest {
  title: string;
  body: ReactNode;
  confirm: string;
  danger?: boolean;
}

/** A modal confirmation; resolves with the user's choice. */
export function useConfirm(): [ReactNode, (r: ConfirmRequest) => Promise<boolean>] {
  const [req, setReq] = useState<(ConfirmRequest & { resolve: (v: boolean) => void }) | null>(null);
  const ref = useRef<HTMLDialogElement>(null);
  const { l10n } = useLocalization();
  useEffect(() => {
    const d = ref.current;
    if (req && d && !d.open) d.showModal();
  }, [req]);
  const close = (v: boolean) => {
    ref.current?.close();
    req?.resolve(v);
    setReq(null);
  };
  const node = req ? (
    <dialog ref={ref} className="util-dialog" onCancel={() => close(false)} aria-labelledby="util-dialog-title">
      <h2 id="util-dialog-title" className="util-dialog-title">
        {req.title}
      </h2>
      <div className="util-dialog-body">{req.body}</div>
      <div className="util-dialog-actions">
        <Button variant="secondary" onClick={() => close(false)}>
          {l10n.getString("util-cancel")}
        </Button>
        <button
          type="button"
          className={`btn ${req.danger ? "btn-danger" : "btn-primary"}`}
          onClick={() => close(true)}
          autoFocus={!req.danger}
        >
          {req.confirm}
        </button>
      </div>
    </dialog>
  ) : null;
  const ask = (r: ConfirmRequest) => new Promise<boolean>((resolve) => setReq({ ...r, resolve }));
  return [node, ask];
}
