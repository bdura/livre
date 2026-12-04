// The threshold strip: a slider per field of `livre-layout`'s `Thresholds`, regrouping the
// page as it moves, and a button copying the changed values as Rust. The table and the
// functions over it (changed fields, address parameters, the Rust snippet) are free of the
// DOM so that Node can test them; the strip is built only when `mountThresholds` is called.
//
// Defaults are never written here: they come from wasm's `default_thresholds()`, passed to
// `mountThresholds`, so the page always starts from `livre-layout`'s own values.

import type { Thresholds } from "./pkg/livre_wasm.js";

/** A field of `Thresholds`. */
export type ThresholdField = keyof Thresholds;

/** How the strip shows one threshold. */
export interface ThresholdSpec {
  field: ThresholdField;
  label: string;
  /** What the threshold bounds: the field's doc comment in `livre-layout`, shortened. */
  title: string;
  /** The parameter carrying the value in the page's address. */
  param: string;
  min: number;
  max: number;
  step: number;
}

/** The five thresholds, in the order of `Thresholds`' fields: line rules, then paragraph rules. */
export const THRESHOLDS: readonly ThresholdSpec[] = [
  {
    field: "baseline_tolerance",
    label: "baseline",
    title:
      "How far a run's start may lie from the line's baseline, across it, for the run to join the line. A fraction of the font size.",
    param: "baseline",
    min: 0,
    max: 2,
    step: 0.01,
  },
  {
    field: "space_gap",
    label: "space gap",
    title:
      "The gap along the baseline above which a space is guessed between two runs; a gap backwards by more than this starts a new line. A fraction of the font size.",
    param: "space",
    min: 0,
    max: 1,
    step: 0.01,
  },
  {
    field: "alignment_tolerance",
    label: "alignment",
    title:
      "How far a line's start may lie from the previous line's start, along the baseline, for the line to join its paragraph. A fraction of the font size.",
    param: "alignment",
    min: 0,
    max: 3,
    step: 0.01,
  },
  {
    field: "max_leading",
    label: "max leading",
    title:
      "How far below the previous line a line may lie for it to join its paragraph. A fraction of the font size.",
    param: "leading",
    min: 0,
    max: 5,
    step: 0.01,
  },
  {
    field: "size_tolerance",
    label: "size",
    title:
      "How much two consecutive lines' font sizes may differ, relatively, for them to share a paragraph: keeps a heading out of the body under it.",
    param: "size",
    min: 0,
    max: 0.5,
    step: 0.01,
  },
];

/** `value` as a whole number of `step`s: two values a step's noise apart count the same. */
function steps(value: number, step: number): number {
  return Math.round(value / step);
}

/** `value` within `spec`'s range, on its step. Not a number gives the minimum. */
export function clampThreshold(value: number, spec: ThresholdSpec): number {
  if (!Number.isFinite(value)) return spec.min;
  const clamped = Math.min(Math.max(value, spec.min), spec.max);
  // Rounded to the step's decimals too, so 0.07 does not read back as 0.07000000000000001.
  return Number((steps(clamped, spec.step) * spec.step).toFixed(decimals(spec.step)));
}

/** The decimals `step` is written with: 2 for 0.01. */
function decimals(step: number): number {
  return Math.max(0, Math.ceil(-Math.log10(step)));
}

/**
 * The fields of `thresholds` that differ from `defaults` at their slider's step, in the
 * table's order. The defaults are f32 values read in JavaScript, so a step's noise is no
 * difference.
 */
export function changedThresholds(thresholds: Thresholds, defaults: Thresholds): ThresholdField[] {
  return THRESHOLDS.filter(
    ({ field, step }) => steps(thresholds[field], step) !== steps(defaults[field], step),
  ).map(({ field }) => field);
}

/** `value` on `spec`'s range and step, in its shortest decimal form: "0.8", "5". */
function shortest(value: number, spec: ThresholdSpec): string {
  return String(clampThreshold(value, spec));
}

/**
 * Put in `params` a parameter per threshold that differs from `defaults`, and remove those
 * of the others, so a link carries what is on screen and nothing more. Other parameters are
 * left alone.
 */
export function writeThresholds(
  params: URLSearchParams,
  thresholds: Thresholds,
  defaults: Thresholds,
): void {
  const differing = new Set(changedThresholds(thresholds, defaults));
  for (const spec of THRESHOLDS) {
    if (differing.has(spec.field)) params.set(spec.param, shortest(thresholds[spec.field], spec));
    else params.delete(spec.param);
  }
}

/**
 * The thresholds `params` gives: `defaults`, but for the parameters holding a number, which
 * are clamped to their slider's range. A parameter holding anything else is ignored.
 */
export function readThresholds(params: URLSearchParams, defaults: Thresholds): Thresholds {
  const thresholds = { ...defaults };
  for (const spec of THRESHOLDS) {
    const text = params.get(spec.param)?.trim();
    // `Number("")` is 0: an empty parameter is no value, not the minimum.
    if (!text) continue;
    const value = Number(text);
    if (Number.isFinite(value)) thresholds[spec.field] = clampThreshold(value, spec);
  }
  return thresholds;
}

/**
 * Rust building `thresholds` from `livre-layout`'s `Thresholds::default()`, a line per field
 * that differs from `defaults`. `Thresholds` is `#[non_exhaustive]`: outside its crate it
 * cannot be written as a literal, only assigned field by field.
 */
export function rustSnippet(thresholds: Thresholds, defaults: Thresholds): string {
  const changed = changedThresholds(thresholds, defaults);
  if (changed.length === 0) return "let thresholds = Thresholds::default();";
  const assignments = THRESHOLDS.filter(({ field }) => changed.includes(field)).map((spec) => {
    const value = shortest(thresholds[spec.field], spec);
    // `2` is an integer literal in Rust, which an `f32` field refuses.
    return `thresholds.${spec.field} = ${value.includes(".") ? value : `${value}.0`};`;
  });
  return ["let mut thresholds = Thresholds::default();", ...assignments].join("\n");
}

/**
 * Make `button` copy `snippet()` to the clipboard, saying "copied" for a moment. Where the
 * browser refuses the clipboard, `fallback` shows the snippet selected instead, for the
 * visitor to copy, until it loses focus.
 */
export function mountCopy(
  button: HTMLButtonElement,
  fallback: HTMLTextAreaElement,
  snippet: () => string,
): void {
  const label = button.textContent;
  let timer: ReturnType<typeof setTimeout> | undefined;
  button.addEventListener("click", async () => {
    const text = snippet();
    try {
      await navigator.clipboard.writeText(text);
    } catch {
      fallback.value = text;
      fallback.rows = text.split("\n").length;
      fallback.hidden = false;
      fallback.focus();
      fallback.select();
      return;
    }
    fallback.hidden = true;
    clearTimeout(timer);
    button.textContent = "copied";
    timer = setTimeout(() => {
      button.textContent = label;
    }, 1200);
  });
  fallback.addEventListener("blur", () => {
    fallback.hidden = true;
  });
}

/** One row of the strip. */
interface Row {
  spec: ThresholdSpec;
  range: HTMLInputElement;
  number: HTMLInputElement;
  mark: HTMLElement;
  reset: HTMLButtonElement;
}

/**
 * Build the strip into `container` from `THRESHOLDS`, starting from `thresholds`, and
 * keep `thresholds` up to date as the visitor moves a slider, types a value or resets one:
 * the object is mutated in place, then `changed` is called, at most once per animation
 * frame. `resetAll` is the button putting every threshold back to `defaults`.
 */
export function mountThresholds(
  container: HTMLElement,
  resetAll: HTMLButtonElement,
  thresholds: Thresholds,
  defaults: Thresholds,
  changed: () => void,
): void {
  // A drag fires `input` faster than the page can regroup: one regroup per frame.
  let scheduled = false;
  const schedule = () => {
    if (scheduled) return;
    scheduled = true;
    requestAnimationFrame(() => {
      scheduled = false;
      changed();
    });
  };

  const rows = THRESHOLDS.map((spec) => row(spec));
  container.replaceChildren(...rows.map(({ element }) => element));

  /** Show the current values and which differ from the defaults. */
  const sync = (except?: HTMLInputElement) => {
    const differing = new Set(changedThresholds(thresholds, defaults));
    for (const { spec, range, number, mark, reset } of rows.map(({ parts }) => parts)) {
      const value = clampThreshold(thresholds[spec.field], spec);
      range.value = String(value);
      // The field being typed into keeps what the visitor wrote until they leave it.
      if (number !== except) number.value = value.toFixed(decimals(spec.step));
      const differs = differing.has(spec.field);
      // Invisible, not `hidden`: they keep their cells, so the slider keeps its width
      // when its value starts to differ mid-drag. Invisible, the reset leaves the tab order.
      mark.classList.toggle("invisible", !differs);
      reset.classList.toggle("invisible", !differs);
    }
    resetAll.disabled = differing.size === 0;
  };

  const set = (field: ThresholdField, value: number, except?: HTMLInputElement) => {
    thresholds[field] = value;
    sync(except);
    schedule();
  };

  function row(spec: ThresholdSpec): { element: HTMLElement; parts: Row } {
    const id = `threshold-${spec.param}`;
    const element = document.createElement("div");
    element.className = "threshold-row";

    const label = document.createElement("label");
    label.htmlFor = id;
    label.title = spec.title;
    label.className = "truncate text-zinc-600 dark:text-zinc-400";
    label.textContent = spec.label;

    const range = document.createElement("input");
    range.type = "range";
    range.id = id;
    range.className = "threshold-range";
    range.title = spec.title;
    range.min = String(spec.min);
    range.max = String(spec.max);
    range.step = String(spec.step);

    const mark = document.createElement("span");
    mark.className = "mx-auto size-2 rounded-full bg-livre";
    mark.setAttribute("role", "img");
    mark.setAttribute("aria-label", "changed");
    mark.title = "Differs from livre-layout's default";

    const reset = document.createElement("button");
    reset.type = "button";
    reset.className =
      "rounded px-1 leading-none text-zinc-400 hover:text-zinc-900 focus-visible:outline-2 focus-visible:outline-zinc-400 dark:text-zinc-500 dark:hover:text-white";
    reset.textContent = "×";
    reset.setAttribute("aria-label", `Reset ${spec.label} to its default`);
    reset.title = "Reset to the default";

    const number = document.createElement("input");
    number.type = "number";
    number.min = String(spec.min);
    number.max = String(spec.max);
    number.step = String(spec.step);
    number.inputMode = "decimal";
    number.className =
      "w-14 rounded-md bg-transparent px-1 py-0.5 text-right font-mono text-zinc-950 tabular-nums [appearance:textfield] focus:bg-zinc-100 focus:outline-none dark:text-white dark:focus:bg-white/10 [&::-webkit-inner-spin-button]:appearance-none";
    number.setAttribute("aria-label", `${spec.label}, value`);

    // `input`, not only `change`: the page regroups while the slider moves.
    range.addEventListener("input", () =>
      set(spec.field, clampThreshold(range.valueAsNumber, spec)),
    );
    number.addEventListener("input", () => {
      // A field emptied or half typed ("0.") holds no number yet: wait for one.
      if (number.value === "" || !Number.isFinite(number.valueAsNumber)) return;
      set(spec.field, clampThreshold(number.valueAsNumber, spec), number);
    });
    // Leaving the field shows the value that applies, clamped and on the step.
    number.addEventListener("change", () => sync());
    number.addEventListener("blur", () => sync());
    reset.addEventListener("click", () => {
      set(spec.field, defaults[spec.field]);
      range.focus();
    });

    element.append(label, range, mark, reset, number);
    return { element, parts: { spec, range, number, mark, reset } };
  }

  resetAll.addEventListener("click", () => {
    Object.assign(thresholds, defaults);
    sync();
    schedule();
    // The button has just disabled itself: keep the keyboard in the strip.
    rows[0]?.parts.range.focus();
  });

  sync();
}
