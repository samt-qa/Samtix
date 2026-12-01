// The Text Tools actions, grouped as in the menu. Mirrors
// `samtix_text_core::transform::Transform::ALL` (ids and order) and
// `Transform::default_on` (everything but the developer group).

export type TextActionGroup = "arabic" | "case" | "lines" | "developer" | "info";

export const TEXT_ACTION_GROUPS: { group: TextActionGroup; actions: string[] }[] = [
  {
    group: "arabic",
    actions: [
      "remove_tashkeel",
      "remove_tatweel",
      "normalize_letters",
      "digits_arabic",
      "digits_latin",
      "transliterate",
    ],
  },
  { group: "case", actions: ["upper", "lower", "title", "sentence"] },
  {
    group: "lines",
    actions: [
      "trim_spaces",
      "remove_empty_lines",
      "sort_asc",
      "sort_desc",
      "remove_duplicate_lines",
      "reverse_lines",
      "join_lines",
      "unwrap_paragraphs",
    ],
  },
  {
    group: "developer",
    actions: [
      "base64_encode",
      "base64_decode",
      "url_encode",
      "url_decode",
      "json_pretty",
      "json_minify",
      "escape_quotes",
      "unescape_quotes",
    ],
  },
  { group: "info", actions: ["counts"] },
];

/** Settings key of an action's switch (`config::action_key`). */
export const actionKey = (id: string) => `action_${id}`;

/** `TextToolsConfig::default_settings()`. */
export function textToolsDefaults(): Record<string, unknown> {
  const s: Record<string, unknown> = {
    layout_fix: true,
    hotkey: "Win+Shift+K",
    layout_switch: true,
    layout_select_line: true,
    menu: true,
    menu_hotkey: "Win+Shift+E",
  };
  for (const g of TEXT_ACTION_GROUPS) {
    for (const a of g.actions) s[actionKey(a)] = g.group !== "developer";
  }
  s.normalize_hamza = true;
  s.normalize_taa_marbuta = true;
  s.normalize_alef_maqsura = true;
  return s;
}
