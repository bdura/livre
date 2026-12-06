// The thresholds section: a slider per field of `livre-layout`'s `Thresholds` over the
// histogram of the measure it bounds, regrouping the page as it moves, and a button copying
// the changed values as Rust. The table and the functions over it (changed fields, address
// parameters, the summary, the Rust snippet) are free of the DOM so that Node can test them;
// the section is built only when `mountThresholds` is called.
//
// Defaults are never written here: they come from wasm's `default_thresholds()`, passed to
// `mountThresholds`, so the page always starts from `livre-layout`'s own values.

import {
  type Axis,
  binValues,
  type Bins,
  flips,
  histogramAxis,
  isLineField,
  measureValues,
  splitByCut,
} from "./histogram.js";
import type { Layout, Thresholds } from "./pkg/livre_wasm.js";
import { element as svgElement } from "./svg.js";

/** A field of `Thresholds`. */
export type ThresholdField = keyof Thresholds;

/** How the strip shows one threshold. */
export interface ThresholdSpec {
  field: ThresholdField;
  /** The short name shown beside the slider; `title` is the tooltip explaining it. */
  label: string;
  /** What the threshold bounds: the field's doc comment in `livre-layout`, shortened. */
  title: string;
  /** The parameter carrying the value in the page's address. */
  param: string;
  /** The slider's lowest value. */
  min: number;
  /** The slider's highest value. */
  max: number;
  /** The slider's increment, which also sets the precision values are rounded to. */
  step: number;
}

/** The six thresholds, in the order of `Thresholds`' fields: line rules, then paragraph rules. */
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
    field: "column_gap",
    label: "column gap",
    title:
      "The gap along the baseline above which the next run starts a new line: a gutter between table cells or columns, not a word space. A fraction of the font size.",
    param: "column",
    min: 0,
    max: 5,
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
 * Make `button` copy `snippet()` to the clipboard, saying "Copied" for a moment in its
 * `[data-copy-label]` element, else in the button itself. Where the browser refuses the
 * clipboard, `fallback` shows the snippet selected instead, for the visitor to copy, until
 * it loses focus.
 */
export function mountCopy(
  button: HTMLButtonElement,
  fallback: HTMLTextAreaElement,
  snippet: () => string,
): void {
  const target = button.querySelector<HTMLElement>("[data-copy-label]") ?? button;
  const label = target.textContent;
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
    target.textContent = "Copied";
    timer = setTimeout(() => {
      target.textContent = label;
    }, 1200);
  });
  fallback.addEventListener("blur", () => {
    fallback.hidden = true;
  });
}

/** A threshold's controls and track, built once and redrawn in place. */
interface Row {
  spec: ThresholdSpec;
  element: HTMLElement;
  range: HTMLInputElement;
  number: HTMLInputElement;
  mark: HTMLElement;
  reset: HTMLButtonElement;
  /** "N join · M break", or the flip count during a drag. */
  counts: HTMLElement;
  /** The track's halves: one, or two for the space gap, the mirrored one first. */
  halves: Half[];
}

/** One half of a track: bars over an axis, the cut, the default's tick, a slider over them. */
interface Half {
  /** The part of the measure's axis the half spans, and the bins drawn across it. */
  axis: Axis;
  bins: [number, number];
  /** Of the threshold's value, the measure's value the half cuts at: `-t` for the mirror. */
  sign: 1 | -1;
  bars: SVGSVGElement;
  cut: HTMLElement;
  tick: HTMLElement;
  input: HTMLInputElement;
}

/** What the page needs from the section after mounting. */
export interface ThresholdStrip {
  /** Redraw the tracks from the current layout: call it after every regroup. */
  refresh(): void;
  /** Open the rows, as the header's button does; nothing if they are open. */
  open(): void;
}

/** The section's elements outside its rows, written in the page's markup. */
export interface ThresholdElements {
  /** The header's button opening and closing the rows: `aria-expanded`, `aria-controls`. */
  toggle: HTMLButtonElement;
  /** In the header: closed, `thresholdSummary`; open, "defaults" or nothing. */
  summary: HTMLElement;
  /** Open and with a value changed, the button putting every threshold back. */
  resetAll: HTMLButtonElement;
  /** Open only, the button copying the Rust snippet. */
  copy: HTMLButtonElement;
  /** Where the rows go, shown only while open. */
  rows: HTMLElement;
}

/** Bins per histogram, over the whole axis: the space gap's two halves share them. */
const BINS = 40;
/** The bars' height, in pixels, at the fullest bin. */
const BARS_HEIGHT = 20;

/** The keys that move a range input's value. */
const SLIDER_KEYS = new Set([
  "ArrowLeft",
  "ArrowRight",
  "ArrowUp",
  "ArrowDown",
  "PageUp",
  "PageDown",
  "Home",
  "End",
]);

/**
 * The closed section's line: "defaults" when every threshold is at its default, else each
 * changed one's label and value at its step's precision, in `THRESHOLDS`' order, joined by
 * " · ": "max leading 2.40 · size 0.10".
 */
export function thresholdSummary(thresholds: Thresholds, defaults: Thresholds): string {
  const changed = new Set(changedThresholds(thresholds, defaults));
  if (changed.size === 0) return "defaults";
  return THRESHOLDS.filter(({ field }) => changed.has(field))
    .map((spec) => `${spec.label} ${fixedAtStep(thresholds[spec.field], spec)}`)
    .join(" · ");
}

/** `value` on `spec`'s range, with as many decimals as its step: "2.40" for 2.4. */
function fixedAtStep(value: number, spec: ThresholdSpec): string {
  return clampThreshold(value, spec).toFixed(decimals(spec.step));
}

/** Where `value` lies across `axis`, as a percentage clamped to the axis. */
function across(value: number, { min, max }: Axis): number {
  return Math.min(Math.max(((value - min) / (max - min)) * 100, 0), 100);
}

/**
 * How the threshold at `value` decides a measure of `field`: it joins, joins with a space
 * guessed (the space gap past `+t`), or breaks.
 */
function decision(
  field: ThresholdField,
  value: number,
  measure: number,
): "join" | "space" | "break" {
  switch (field) {
    case "space_gap":
      return measure < -value ? "break" : measure > value ? "space" : "join";
    // A line at or above the previous one is no step down: it never joins on leading.
    case "max_leading":
      return measure > 0 && measure <= value ? "join" : "break";
    default:
      return measure <= value ? "join" : "break";
  }
}

/** How many of `values` the threshold at `value` joins, a guessed space included. */
function joined(field: ThresholdField, values: readonly number[], value: number): number {
  switch (field) {
    // Joins from `-t` on: the cut at `-t` of the negated values.
    case "space_gap":
      return splitByCut(
        values.map((along) => -along),
        value,
      ).under;
    case "max_leading":
      return splitByCut(
        values.filter((below) => below > 0),
        value,
      ).under;
    default:
      return splitByCut(values, value).under;
  }
}

/**
 * Draw into `svg` the bins `from` to `to` (excluded) of `bins`, side by side across its
 * width, their heights scaled by the square root of the count so that a lone value beside a
 * crowded bin still shows, each coloured by how the threshold decides its middle.
 */
function drawBars(
  svg: SVGSVGElement,
  bins: Bins,
  [from, to]: [number, number],
  decide: (measure: number) => "join" | "space" | "break",
): void {
  const { axis, counts } = bins;
  const fullest = Math.max(1, ...counts.slice(from, to));
  const width = (axis.max - axis.min) / counts.length;
  const shown = (to - from) * width;
  const start = axis.min + from * width;
  // Of the shown part of the axis, as a percentage of the svg's width.
  const at = (value: number) => ((value - start) / shown) * 100;
  const bars: SVGElement[] = [];
  for (let index = from; index < to; index++) {
    const count = counts[index] ?? 0;
    if (count === 0) continue;
    const low = axis.min + index * width;
    const high = low + width;
    const height = Math.max(2, BARS_HEIGHT * Math.sqrt(count / fullest));
    const side = decide((low + high) / 2);
    bars.push(
      svgElement("rect", {
        x: `${at(low) + 0.4}%`,
        width: `${Math.max(0, at(high) - at(low) - 0.8)}%`,
        y: BARS_HEIGHT - height,
        height,
        rx: 1,
        class:
          side === "join"
            ? "fill-pink-400 dark:fill-pink-400/80"
            : side === "space"
              ? "fill-pink-200 dark:fill-pink-400/35"
              : "fill-zinc-400 dark:fill-zinc-500",
      }),
    );
  }
  svg.replaceChildren(...bars);
}

/**
 * Build the section's rows into `elements.rows` from `THRESHOLDS`, starting from
 * `thresholds`, and keep `thresholds` up to date as the visitor moves a slider, types a value
 * or resets one: the object is mutated in place, then `changed` is called, at most once per
 * animation frame.
 *
 * The section opens and closes on its header's button only, closed at first: nothing in it
 * changes size on hover. Open, each row's track is the histogram of its measure over
 * `layout()`, the current page's grouping, with the slider's thumb as the cut; while a
 * slider is dragged or moved from the keys, its row counts the boundaries flipped since.
 */
export function mountThresholds(
  elements: ThresholdElements,
  thresholds: Thresholds,
  defaults: Thresholds,
  layout: () => Layout | null,
  changed: () => void,
): ThresholdStrip {
  const { toggle, summary, resetAll, copy, rows: container } = elements;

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

  let open = false;
  /** The row whose slider is held, and the grouping when it was taken. */
  let dragged: { row: Row; from: Layout | null } | null = null;

  /** Show the current values, which differ from the defaults, and the header. */
  const sync = (except?: HTMLInputElement) => {
    const differing = new Set(changedThresholds(thresholds, defaults));
    for (const { spec, halves, number, mark, reset } of rows) {
      const value = clampThreshold(thresholds[spec.field], spec);
      for (const { input } of halves) input.value = String(value);
      // The field being typed into keeps what the visitor wrote until they leave it.
      if (number !== except) number.value = value.toFixed(decimals(spec.step));
      const differs = differing.has(spec.field);
      // Invisible, not `hidden`: they keep their cells. Invisible, the reset leaves the tab
      // order and the dot the accessibility tree.
      mark.classList.toggle("invisible", !differs);
      reset.classList.toggle("invisible", !differs);
    }
    summary.textContent = open
      ? differing.size === 0
        ? "defaults"
        : ""
      : thresholdSummary(thresholds, defaults);
    resetAll.hidden = !open || differing.size === 0;
    if (open) for (const row of rows) draw(row);
  };

  const set = (field: ThresholdField, value: number, except?: HTMLInputElement) => {
    thresholds[field] = value;
    sync(except);
    schedule();
  };

  const setOpen = (next: boolean) => {
    open = next;
    toggle.setAttribute("aria-expanded", String(open));
    container.hidden = !open;
    copy.hidden = !open;
    sync();
  };
  toggle.addEventListener("click", () => setOpen(!open));

  /** Draw `row`'s bars, cut, default tick and counts from the current layout. */
  function draw(row: Row): void {
    const { spec, halves, counts } = row;
    const current = layout();
    const value = thresholds[spec.field];
    const values = current ? measureValues(current, spec.field) : [];
    const bins = binValues(values, histogramAxis(spec), BINS);
    for (const half of halves) {
      drawBars(half.bars, bins, half.bins, (measure) => decision(spec.field, value, measure));
      half.cut.style.left = `${across(half.sign * value, half.axis)}%`;
      half.tick.style.left = `${across(half.sign * defaults[spec.field], half.axis)}%`;
    }

    const flipping = dragged?.row === row;
    counts.classList.toggle("text-pink-700", flipping);
    counts.classList.toggle("dark:text-pink-300", flipping);
    counts.classList.toggle("font-medium", flipping);
    counts.classList.toggle("text-zinc-600", !flipping);
    counts.classList.toggle("dark:text-zinc-400", !flipping);
    if (flipping) {
      const from = dragged?.from;
      const flip =
        from && current ? flips(from, current)[isLineField(spec.field) ? "runs" : "lines"] : null;
      counts.textContent = flip ? `${flip.joined + flip.broken} flip` : "";
    } else if (current) {
      const joins = joined(spec.field, values, value);
      counts.textContent = `${joins} join · ${values.length - joins} break`;
    } else {
      counts.textContent = "not grouped";
    }
  }

  /** Hold `row`'s slider: its counts become the flips since now, until `release`. */
  const hold = (row: Row) => {
    if (dragged?.row === row) return;
    dragged = { row, from: layout() };
    draw(row);
  };
  const release = () => {
    if (!dragged) return;
    const { row } = dragged;
    dragged = null;
    draw(row);
  };

  // Built after `hold` and `release` are defined, since the rows' listeners close over them.
  const rows = THRESHOLDS.map((spec) => row(spec));
  container.replaceChildren(...rows.map(({ element }) => element));

  function row(spec: ThresholdSpec): Row {
    const id = `threshold-${spec.param}`;
    const element = document.createElement("div");

    const head = document.createElement("div");
    head.className = "threshold-head";

    const label = document.createElement("label");
    label.htmlFor = id;
    label.title = spec.title;
    label.className = "truncate font-medium text-zinc-900 dark:text-zinc-100";
    label.textContent = spec.label;

    const counts = document.createElement("span");
    counts.className =
      "truncate text-right text-[11px] text-zinc-600 tabular-nums dark:text-zinc-400";
    // Read out when it changes, as the slider moves.
    counts.setAttribute("aria-live", "polite");

    const mark = document.createElement("span");
    mark.className = "size-1.5 rounded-full bg-livre";
    mark.setAttribute("role", "img");
    mark.setAttribute("aria-label", "changed");
    mark.title = "Differs from livre-layout's default";

    const number = document.createElement("input");
    number.type = "number";
    number.min = String(spec.min);
    number.max = String(spec.max);
    number.step = String(spec.step);
    number.inputMode = "decimal";
    number.className =
      "w-full rounded-md bg-transparent px-1 py-0.5 text-right font-mono text-zinc-950 tabular-nums ring-1 ring-zinc-200 [appearance:textfield] ring-inset focus:bg-zinc-100 focus:ring-zinc-500 focus:outline-none dark:text-white dark:ring-white/10 dark:focus:bg-white/10 dark:focus:ring-zinc-400 [&::-webkit-inner-spin-button]:appearance-none";
    number.setAttribute("aria-label", `${spec.label}, value`);

    const reset = document.createElement("button");
    reset.type = "button";
    reset.className =
      "rounded leading-none text-zinc-600 hover:text-zinc-950 focus-visible:outline-2 focus-visible:outline-zinc-400 dark:text-zinc-400 dark:hover:text-white";
    reset.textContent = "↺";
    reset.setAttribute("aria-label", `Reset ${spec.label} to its default`);
    reset.title = `Reset to the default, ${fixedAtStep(defaults[spec.field], spec)}`;

    head.append(label, counts, mark, number, reset);

    // The space gap cuts its signed measure at `-t` and `+t`: a second slider, mirrored
    // left of the first, so that each cut sits under a thumb.
    const axis = histogramAxis(spec);
    const halves =
      spec.field === "space_gap"
        ? [
            half({ min: axis.min, max: 0 }, [0, BINS / 2], -1),
            half({ min: 0, max: axis.max }, [BINS / 2, BINS], 1),
          ]
        : [half(axis, [0, BINS], 1)];
    const [main] = halves.slice(-1);
    if (!main) throw new Error("a track has a half");
    main.input.id = id;

    const track = document.createElement("div");
    track.className = "threshold-track";
    track.append(...halves.map(({ input }) => input.parentElement as HTMLElement));

    const parts: Row = { spec, element, range: main.input, number, mark, reset, counts, halves };

    for (const { input } of halves) {
      // `input`, not only `change`: the page regroups while the slider moves.
      input.addEventListener("input", () =>
        set(spec.field, clampThreshold(input.valueAsNumber, spec)),
      );
      input.addEventListener("pointerdown", () => hold(parts));
      input.addEventListener("keydown", (event) => {
        if (SLIDER_KEYS.has(event.key)) hold(parts);
      });
      input.addEventListener("keyup", release);
      input.addEventListener("blur", release);
    }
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
      main.input.focus();
    });

    element.append(head, track);
    return parts;

    /** A half of the track over `axis`, drawing `bins`, cutting at `sign` times the value. */
    function half(axis: Axis, bins: [number, number], sign: 1 | -1): Half {
      const wrapper = document.createElement("div");
      wrapper.className = sign < 0 ? "threshold-half threshold-mirror" : "threshold-half";
      const bars = svgElement("svg", {
        class: "threshold-bars",
        height: BARS_HEIGHT,
        "aria-hidden": "true",
      });
      const tick = document.createElement("span");
      tick.className = "threshold-default";
      tick.title = `The default, ${fixedAtStep(defaults[spec.field], spec)}`;
      const cut = document.createElement("span");
      cut.className = "threshold-cut";
      const input = document.createElement("input");
      input.type = "range";
      input.className = "threshold-range";
      input.title = spec.title;
      input.min = String(spec.min);
      input.max = String(spec.max);
      input.step = String(spec.step);
      if (sign < 0) {
        input.dir = "rtl";
        input.title =
          "The same gap, backwards: a run starting farther back than this before the line's end starts a new line.";
        // One value, one control: the keyboard and assistive technologies use the other.
        input.tabIndex = -1;
        input.setAttribute("aria-hidden", "true");
      }
      wrapper.append(bars, tick, cut, input);
      return { axis, bins, sign, bars, cut, tick, input };
    }
  }

  // On the window: the pointer may be released anywhere, a drag having left the track.
  window.addEventListener("pointerup", release);
  window.addEventListener("pointercancel", release);

  resetAll.addEventListener("click", () => {
    Object.assign(thresholds, defaults);
    sync();
    schedule();
    // The button has just hidden itself: keep the keyboard in the section.
    rows[0]?.range.focus();
  });

  setOpen(false);
  return {
    refresh() {
      if (open) for (const row of rows) draw(row);
    },
    open() {
      if (!open) setOpen(true);
    },
  };
}
