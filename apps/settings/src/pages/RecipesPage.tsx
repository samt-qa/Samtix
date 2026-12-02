// Recipes: the user's own chains of Samtix tools, each on a shortcut. A
// recipe is a list of step blocks; the first block is where it starts, and
// "add a step" only offers what can take the value the chain has so far.

import { useLocalization } from "@fluent/react";
import { useId, type ReactNode } from "react";
import { api, type ModuleId } from "../api";
import { BUILTIN_FORMATS } from "../colorFormats";
import { Button, Group, Select, Switch } from "../components/Controls";
import { HotkeyRecorder } from "../components/HotkeyRecorder";
import { WarningIcon } from "../components/Icons";
import {
  check,
  EXAMPLES,
  MAX_STEPS,
  newRecipeId,
  newStep,
  nextSteps,
  outputOf,
  RECIPE_TRANSFORMS,
  recipeList,
  SOURCES,
  sourceOf,
  type Data,
  type Problem,
  type RecipeEntry,
  type Step,
  type StepKind,
} from "../recipes";
import { ArrowIcon } from "./ColorFormats";
import { ModulePage, type ModuleCtx } from "./ModulePage";

function TrashIcon() {
  return (
    <svg width={16} height={16} viewBox="0 0 24 24" fill="none" stroke="currentColor" strokeWidth={1.8} aria-hidden focusable={false}>
      <path d="M4 7h16M10 11v6M14 11v6M6 7l1 12a1 1 0 0 0 1 1h8a1 1 0 0 0 1-1l1-12M9 7V4h6v3" />
    </svg>
  );
}

/** Move item `i` of `list` by `d` places (no-op at the ends). */
function moved<T>(list: T[], i: number, d: number): T[] {
  const a = list[i];
  const b = list[i + d];
  if (a === undefined || b === undefined) return list;
  const next = [...list];
  next[i] = b;
  next[i + d] = a;
  return next;
}

export function RecipesPage() {
  const { l10n } = useLocalization();
  const exampleId = useId();
  return (
    <ModulePage id="recipes">
      {(ctx) => {
        const list = recipeList(ctx.settings);
        const save = (next: RecipeEntry[]) => ctx.update({ recipes: next });
        const change = (i: number, patch: Partial<RecipeEntry>) =>
          save(list.map((r, j) => (j === i ? { ...r, ...patch } : r)));
        const add = (steps: Step[], example = "") =>
          save([
            ...list,
            { id: newRecipeId(list), name: "", example, enabled: true, hotkey: "", steps: steps.map((s) => ({ ...s })) },
          ]);
        return (
          <Group title={l10n.getString("rc-group-list")}>
            <div className="row">
              <span className="row-hint">{l10n.getString("rc-intro")}</span>
            </div>
            {list.length === 0 && (
              <div className="row">
                <span className="row-hint">{l10n.getString("rc-empty")}</span>
              </div>
            )}
            {list.map((r, i) => (
              <RecipeCard
                key={r.id}
                ctx={ctx}
                recipe={r}
                first={i === 0}
                last={i === list.length - 1}
                onChange={(patch) => change(i, patch)}
                onMove={(d) => save(moved(list, i, d))}
                onRemove={() => save(list.filter((_, j) => j !== i))}
              />
            ))}
            <div className="row rc-add-row">
              <Button onClick={() => add([{ kind: "selection" }])} disabled={ctx.disabled}>
                {l10n.getString("rc-add")}
              </Button>
              <Select
                id={exampleId}
                value=""
                disabled={ctx.disabled}
                options={[
                  { value: "", label: l10n.getString("rc-add-example") },
                  ...Object.keys(EXAMPLES).map((k) => ({ value: k, label: l10n.getString(`rc-example-${k}`) })),
                ]}
                onChange={(k) => {
                  const steps = EXAMPLES[k];
                  if (steps) add(steps, k);
                }}
              />
            </div>
          </Group>
        );
      }}
    </ModulePage>
  );
}

function problemText(l10n: { getString: (id: string, args?: Record<string, string | number>) => string }, p: Problem) {
  switch (p.kind) {
    case "empty":
    case "no_source":
      return l10n.getString(`rc-problem-${p.kind}`);
    case "too_long":
      return l10n.getString("rc-problem-too_long", { max: MAX_STEPS });
    default:
      return l10n.getString(`rc-problem-${p.kind}`, { n: p.step + 1 });
  }
}

function RecipeCard(props: {
  ctx: ModuleCtx;
  recipe: RecipeEntry;
  first: boolean;
  last: boolean;
  onChange: (patch: Partial<RecipeEntry>) => void;
  onMove: (d: number) => void;
  onRemove: () => void;
}) {
  const { l10n } = useLocalization();
  const nameId = useId();
  const addId = useId();
  const hintId = useId();
  const r = props.recipe;
  const exampleTitle = r.example ? l10n.getString(`rc-example-${r.example}`) : "";
  const title = r.name.trim() || exampleTitle || l10n.getString("rc-untitled");
  const off = !r.enabled || props.ctx.disabled;
  const module: ModuleId = props.ctx.module.id;
  const result = check(r.steps);
  // Edited steps are no longer the example, so its title goes too.
  const setSteps = (steps: Step[]) => props.onChange({ steps, example: "" });

  // What the chain gives before each step (for the "gives" tags and the
  // "add a step" choices).
  const gives: (Data | null)[] = [];
  let data: Data | null = null;
  for (const [i, s] of r.steps.entries()) {
    data = i === 0 ? sourceOf(s.kind) : data && outputOf(s.kind, data);
    gives.push(data);
  }
  const canAdd = data !== null && r.steps.length < MAX_STEPS;
  const choices = data ? nextSteps(data) : [];

  return (
    <div className="row sn-row rc-card" data-stacked="true">
      <div className="sn-head">
        <span className="row-label sn-title">
          <bdi>{title}</bdi>
        </span>
        <div className="row-control">
          <button type="button" className="icon-btn" disabled={props.first} aria-label={l10n.getString("rc-move-up", { name: title })} onClick={() => props.onMove(-1)}>
            <ArrowIcon up />
          </button>
          <button type="button" className="icon-btn" disabled={props.last} aria-label={l10n.getString("rc-move-down", { name: title })} onClick={() => props.onMove(1)}>
            <ArrowIcon up={false} />
          </button>
          <button
            type="button"
            className="icon-btn"
            aria-label={l10n.getString("rc-remove", { name: title })}
            title={l10n.getString("rc-remove", { name: title })}
            onClick={props.onRemove}
          >
            <TrashIcon />
          </button>
          <Switch label={l10n.getString("rc-toggle", { name: title })} checked={r.enabled} onChange={(enabled) => props.onChange({ enabled })} />
        </div>
      </div>

      <label className="row-hint" htmlFor={nameId}>
        {l10n.getString("rc-name")}
      </label>
      <input
        id={nameId}
        className="select cp-input"
        value={r.name}
        disabled={off}
        placeholder={exampleTitle || l10n.getString("rc-name-placeholder")}
        onChange={(e) => props.onChange({ name: e.target.value })}
      />

      <span className="row-hint">{l10n.getString("rc-steps")}</span>
      <ol className="rc-steps">
        {r.steps.map((s, i) => (
          <StepBlock
            key={i}
            step={s}
            index={i}
            gives={gives[i] ?? null}
            disabled={off}
            last={i === r.steps.length - 1}
            onChange={(next) => setSteps(r.steps.map((o, j) => (j === i ? next : o)))}
            onMove={(d) => setSteps(moved(r.steps, i, d))}
            onRemove={() => setSteps(r.steps.filter((_, j) => j !== i))}
          />
        ))}
      </ol>
      {r.steps.length === 0 ? (
        <div className="rc-add-step">
          <Select
            id={addId}
            value=""
            disabled={off}
            options={[
              { value: "", label: l10n.getString("rc-pick-source") },
              ...SOURCES.map((k) => ({ value: k, label: l10n.getString(`rc-step-${k}`) })),
            ]}
            onChange={(k) => k && setSteps([newStep(k as StepKind)])}
          />
        </div>
      ) : (
        canAdd && (
          <div className="rc-add-step">
            <Select
              id={addId}
              value=""
              disabled={off}
              options={[
                { value: "", label: l10n.getString("rc-add-step") },
                ...choices.map((k) => ({ value: k, label: l10n.getString(`rc-step-${k}`) })),
              ]}
              onChange={(k) => k && setSteps([...r.steps, newStep(k as StepKind)])}
            />
          </div>
        )
      )}

      {"problem" in result && (
        <div className="rc-problem" role="status">
          <WarningIcon size={16} />
          <span>
            {problemText(l10n, result.problem)} {l10n.getString("rc-inactive")}
          </span>
        </div>
      )}

      <div className="sn-hotkey">
        <span className="row-hint" id={hintId}>
          {l10n.getString("rc-hotkey")}
        </span>
        <HotkeyRecorder
          module={module}
          field={`recipe:${r.id}`}
          value={r.hotkey}
          defaultValue=""
          onChange={(hotkey) => props.onChange({ hotkey })}
          disabled={off}
          hintId={hintId}
          emptyLabel={l10n.getString("rc-hotkey-none")}
          resetLabel={l10n.getString("rc-hotkey-clear")}
        />
      </div>
    </div>
  );
}

function StepBlock(props: {
  step: Step;
  index: number;
  gives: Data | null;
  disabled: boolean;
  last: boolean;
  onChange: (s: Step) => void;
  onMove: (d: number) => void;
  onRemove: () => void;
}) {
  const { l10n } = useLocalization();
  const a = useId();
  const b = useId();
  const s = props.step;
  const n = props.index + 1;
  const isSource = props.index === 0;
  const set = (patch: Partial<Step>) => props.onChange({ ...s, ...patch });

  let params: ReactNode = null;
  switch (s.kind) {
    case "transform":
      params = (
        <Select
          id={a}
          value={s.transform ?? "upper"}
          disabled={props.disabled}
          options={RECIPE_TRANSFORMS.map((t) => ({ value: t, label: l10n.getString(`tt-action-${t}`) }))}
          onChange={(transform) => set({ transform })}
        />
      );
      break;
    case "color_format":
      params = (
        <Select
          id={a}
          value={s.format ?? "HEX"}
          disabled={props.disabled}
          options={BUILTIN_FORMATS.map((f) => ({ value: f, label: f }))}
          onChange={(format) => set({ format })}
        />
      );
      break;
    case "replace":
      params = (
        <span className="rc-params">
          <input
            id={a}
            className="select cp-input rc-input"
            dir="auto"
            value={s.find ?? ""}
            disabled={props.disabled}
            placeholder={l10n.getString("rc-find")}
            aria-label={l10n.getString("rc-find")}
            onChange={(e) => set({ find: e.target.value })}
          />
          <input
            id={b}
            className="select cp-input rc-input"
            dir="auto"
            value={s.with ?? ""}
            disabled={props.disabled}
            placeholder={l10n.getString("rc-with")}
            aria-label={l10n.getString("rc-with")}
            onChange={(e) => set({ with: e.target.value })}
          />
        </span>
      );
      break;
    case "template":
      params = (
        <span className="rc-params">
          <input
            id={a}
            className="select cp-input rc-input"
            dir="auto"
            value={s.template ?? ""}
            disabled={props.disabled}
            aria-label={l10n.getString("rc-template")}
            onChange={(e) => set({ template: e.target.value })}
          />
          <span className="row-hint">
            <code dir="ltr">{"{text}"}</code> {l10n.getString("rc-template-hint")}
          </span>
        </span>
      );
      break;
    case "save_image":
      params = (
        <span className="rc-params">
          <Select
            id={a}
            value={s.format === "jpeg" ? "jpeg" : "png"}
            disabled={props.disabled}
            options={[
              { value: "png", label: "PNG" },
              { value: "jpeg", label: "JPEG" },
            ]}
            onChange={(format) => set({ format })}
          />
          <bdi className="rc-folder" dir="auto" title={s.folder || undefined}>
            {s.folder || l10n.getString("rc-folder-default")}
          </bdi>
          <Button
            disabled={props.disabled}
            onClick={() =>
              void api
                .pickFolder()
                .catch(() => null)
                .then((p) => p && set({ folder: p }))
            }
          >
            {l10n.getString("rc-browse")}
          </Button>
          {s.folder && (
            <Button variant="ghost" disabled={props.disabled} onClick={() => set({ folder: "" })}>
              {l10n.getString("rc-folder-reset")}
            </Button>
          )}
        </span>
      );
      break;
    default:
      break;
  }

  return (
    <li className="rc-step" data-gives={props.gives ?? "none"}>
      <span className="rc-num" aria-hidden>
        {n}
      </span>
      <div className="rc-step-body">
        <div className="rc-step-head">
          {isSource ? (
            <Select
              id={`${a}-src`}
              value={s.kind}
              disabled={props.disabled}
              options={SOURCES.map((k) => ({ value: k, label: l10n.getString(`rc-step-${k}`) }))}
              onChange={(kind) => props.onChange(newStep(kind))}
            />
          ) : (
            <span className="rc-step-name">{l10n.getString(`rc-step-${s.kind}`)}</span>
          )}
          {props.gives && <span className="rc-gives">{l10n.getString(`rc-gives-${props.gives}`)}</span>}
          <span className="rc-step-actions">
            <button
              type="button"
              className="icon-btn"
              disabled={props.disabled || props.index <= 1}
              aria-label={l10n.getString("rc-step-move-up", { n })}
              onClick={() => props.onMove(-1)}
            >
              <ArrowIcon up />
            </button>
            <button
              type="button"
              className="icon-btn"
              disabled={props.disabled || isSource || props.last}
              aria-label={l10n.getString("rc-step-move-down", { n })}
              onClick={() => props.onMove(1)}
            >
              <ArrowIcon up={false} />
            </button>
            <button
              type="button"
              className="icon-btn"
              disabled={props.disabled}
              aria-label={l10n.getString("rc-step-remove", { n })}
              title={l10n.getString("rc-step-remove", { n })}
              onClick={props.onRemove}
            >
              <TrashIcon />
            </button>
          </span>
        </div>
        {params}
      </div>
    </li>
  );
}
