// Recipe steps and their type checking. Mirrors
// `crates/modules/recipes/src/model.rs` (kinds, parameters, `check`).

import { BUILTIN_FORMATS } from "./colorFormats";
import { TEXT_ACTION_GROUPS } from "./textActions";

export type Data = "text" | "color" | "image";

export type StepKind =
  | "selection"
  | "clipboard"
  | "pick_color"
  | "screen_region"
  | "screen_full"
  | "screen_window"
  | "transform"
  | "fix_layout"
  | "replace"
  | "template"
  | "color_format"
  | "save_image"
  | "copy_image"
  | "paste"
  | "type"
  | "copy"
  | "notify";

export interface Step {
  kind: StepKind;
  transform?: string;
  find?: string;
  with?: string;
  template?: string;
  format?: string;
  folder?: string;
}

export interface RecipeEntry {
  id: string;
  name: string;
  example: string;
  enabled: boolean;
  hotkey: string;
  steps: Step[];
}

export const MAX_STEPS = 16;

export const SOURCES: StepKind[] = [
  "selection",
  "clipboard",
  "pick_color",
  "screen_region",
  "screen_full",
  "screen_window",
];

/** Every non-source step, in the order the "add step" list shows them. */
export const LATER_STEPS: StepKind[] = [
  "transform",
  "fix_layout",
  "replace",
  "template",
  "color_format",
  "save_image",
  "copy_image",
  "paste",
  "type",
  "copy",
  "notify",
];

/** Transforms a recipe can use (counting gives no text). */
export const RECIPE_TRANSFORMS: string[] = TEXT_ACTION_GROUPS.flatMap((g) => g.actions).filter(
  (a) => a !== "counts",
);

export function sourceOf(kind: StepKind): Data | null {
  switch (kind) {
    case "selection":
    case "clipboard":
      return "text";
    case "pick_color":
      return "color";
    case "screen_region":
    case "screen_full":
    case "screen_window":
      return "image";
    default:
      return null;
  }
}

/** What `kind` gives for `input`, or null when it cannot take it. */
export function outputOf(kind: StepKind, input: Data): Data | null {
  const textual = input === "text" || input === "color";
  switch (kind) {
    case "transform":
    case "fix_layout":
    case "replace":
    case "template":
    case "paste":
    case "type":
    case "copy":
      return textual ? "text" : null;
    case "color_format":
      return input === "color" ? "text" : null;
    case "save_image":
    case "copy_image":
      return input === "image" ? "image" : null;
    case "notify":
      return input;
    default:
      return null;
  }
}

export type Problem =
  | { kind: "empty" }
  | { kind: "too_long" }
  | { kind: "unknown"; step: number }
  | { kind: "no_source" }
  | { kind: "second_source"; step: number }
  | { kind: "mismatch"; step: number };

function stepValid(s: Step): boolean {
  if (s.kind === "transform") return RECIPE_TRANSFORMS.includes(s.transform ?? "");
  if (s.kind === "color_format") return (BUILTIN_FORMATS as readonly string[]).includes(s.format ?? "");
  return SOURCES.includes(s.kind) || LATER_STEPS.includes(s.kind);
}

/** `model::check`: what the last step gives, or the first problem. */
export function check(steps: Step[]): { data: Data } | { problem: Problem } {
  if (steps.length === 0) return { problem: { kind: "empty" } };
  if (steps.length > MAX_STEPS) return { problem: { kind: "too_long" } };
  const bad = steps.findIndex((s) => !stepValid(s));
  if (bad >= 0) return { problem: { kind: "unknown", step: bad } };
  const first = steps[0];
  let data = first ? sourceOf(first.kind) : null;
  if (!data) return { problem: { kind: "no_source" } };
  for (let i = 1; i < steps.length; i++) {
    const s = steps[i];
    if (!s) continue;
    if (sourceOf(s.kind)) return { problem: { kind: "second_source", step: i } };
    const next: Data | null = outputOf(s.kind, data);
    if (!next) return { problem: { kind: "mismatch", step: i } };
    data = next;
  }
  return { data };
}

/** The steps that can follow a chain ending in `data`. */
export function nextSteps(data: Data): StepKind[] {
  return LATER_STEPS.filter((k) => outputOf(k, data) !== null);
}

/** A new step of `kind` with its default parameters. */
export function newStep(kind: StepKind): Step {
  switch (kind) {
    case "transform":
      return { kind, transform: "upper" };
    case "replace":
      return { kind, find: "", with: "" };
    case "template":
      return { kind, template: "{text}" };
    case "color_format":
      return { kind, format: "HEX" };
    case "save_image":
      return { kind, folder: "", format: "png" };
    default:
      return { kind };
  }
}

/** Ready-made chains offered when adding a recipe. */
export const EXAMPLES: Record<string, Step[]> = {
  color_hsl: [{ kind: "pick_color" }, { kind: "color_format", format: "HSL" }, { kind: "paste" }],
  clean_upper: [
    { kind: "selection" },
    { kind: "transform", transform: "trim_spaces" },
    { kind: "transform", transform: "upper" },
    { kind: "paste" },
  ],
  region_jpeg: [
    { kind: "screen_region" },
    { kind: "save_image", folder: "", format: "jpeg" },
    { kind: "copy_image" },
    { kind: "notify" },
  ],
  quote: [{ kind: "selection" }, { kind: "template", template: "«{text}»" }, { kind: "paste" }],
  url_copy: [{ kind: "clipboard" }, { kind: "transform", transform: "url_encode" }, { kind: "copy" }],
};

/** `RecipesConfig::default_settings()`. */
export function recipesDefaults(): Record<string, unknown> {
  return {
    recipes: [
      { id: "color-hsl", name: "", example: "color_hsl", enabled: true, hotkey: "", steps: EXAMPLES.color_hsl },
      { id: "clean-upper", name: "", example: "clean_upper", enabled: true, hotkey: "", steps: EXAMPLES.clean_upper },
    ],
  };
}

const str = (v: unknown, fallback: string) => (typeof v === "string" ? v : fallback);

export function recipeList(settings: Record<string, unknown>): RecipeEntry[] {
  const raw = Array.isArray(settings.recipes) ? (settings.recipes as Record<string, unknown>[]) : [];
  return raw
    .filter((r) => r && typeof r === "object")
    .map((r, i) => ({
      id: str(r.id, "") || `auto-${i}`,
      name: str(r.name, ""),
      example: str(r.example, ""),
      enabled: typeof r.enabled === "boolean" ? r.enabled : true,
      hotkey: str(r.hotkey, ""),
      steps: Array.isArray(r.steps)
        ? (r.steps as Record<string, unknown>[]).map((s) => ({ ...s, kind: str(s?.kind, "") as StepKind }))
        : [],
    }));
}

/** Whether the runner registers this recipe's shortcut. */
export function recipeUsable(r: { enabled?: unknown; steps?: unknown }): boolean {
  if (r.enabled === false || !Array.isArray(r.steps)) return false;
  return "data" in check(r.steps as Step[]);
}

export function newRecipeId(list: { id: string }[]): string {
  let id = "";
  do id = `r${Date.now().toString(36)}${Math.floor(Math.random() * 1296).toString(36)}`;
  while (list.some((r) => r.id === id));
  return id;
}
