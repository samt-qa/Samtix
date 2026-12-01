// Fluent bundles built from the shared `locales/` folder (the same files the
// Rust runner embeds). Only `common.ftl` and `settings.ftl` are needed here.

import { FluentBundle, FluentResource } from "@fluent/bundle";
import { ReactLocalization } from "@fluent/react";
import type { Lang } from "./api";

const sources = import.meta.glob("../../../locales/*/{common,settings}.ftl", {
  query: "?raw",
  import: "default",
  eager: true,
}) as Record<string, string>;

export const LANGS: Lang[] = ["ar", "en"];

export function normalizeLang(lang: string): Lang {
  const primary = lang.split(/[-_]/)[0]?.toLowerCase();
  return primary === "ar" ? "ar" : "en";
}

export function direction(lang: Lang): "rtl" | "ltr" {
  return lang === "ar" ? "rtl" : "ltr";
}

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
export function localization(lang: Lang): ReactLocalization {
  let l10n = cache.get(lang);
  if (!l10n) {
    const bundles = lang === "en" ? [bundle("en")] : [bundle(lang), bundle("en")];
    l10n = new ReactLocalization(bundles);
    cache.set(lang, l10n);
  }
  return l10n;
}
