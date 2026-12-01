// Fluent bundles for the Quick Folders window: `common.ftl` + `folders.ftl`
// from the shared `locales/` folder.

import { FluentBundle, FluentResource } from "@fluent/bundle";
import { ReactLocalization } from "@fluent/react";
import type { Lang } from "../api";

const sources = import.meta.glob("../../../../locales/*/{common,folders}.ftl", {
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
export function foldersLocalization(lang: Lang): ReactLocalization {
  let l10n = cache.get(lang);
  if (!l10n) {
    const bundles = lang === "en" ? [bundle("en")] : [bundle(lang), bundle("en")];
    l10n = new ReactLocalization(bundles);
    cache.set(lang, l10n);
  }
  return l10n;
}
