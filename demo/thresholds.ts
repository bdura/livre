// The threshold strip: a slider per field of `livre-layout`'s `Thresholds`, regrouping the
// page as it moves, and a button copying the changed values as Rust. The table and the
// functions over it (changed fields, address parameters, the Rust snippet) are free of the
// DOM so that Node can test them; the strip is built only when `mountThresholds` is called.
//
// Defaults are never written here: they come from wasm's `default_thresholds()`, passed to
// `mountThresholds`, so the page always starts from `livre-layout`'s own values.

import {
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
  element: HTMLElement;
  range: HTMLInputElement;
  /** The space gap's second slider, mirrored, for the cut at `-t`; the same value. */
  mirror: HTMLInputElement | null;
  number: HTMLInputElement;
  mark: HTMLElement;
  reset: HTMLButtonElement;
  /** The histogram, under the slider: one `<svg>`, or two halves for the space gap. */
  histogram: HTMLElement;
  summary: HTMLElement;
  /** How many boundaries flipped since the pointer went down on the slider. */
  flip: HTMLElement;
}

/** What the strip needs from the page after mounting. */
export interface ThresholdStrip {
  /** Redraw the open histogram from the current layout: call it after every regroup. */
  refresh(): void;
}

/** Bins per histogram, over the whole axis: the space gap's two halves share them. */
const BINS = 40;
/** The bars' height, in pixels, at the fullest bin. */
const BARS_HEIGHT = 36;
/** Room under the bars for the axis' labels, in pixels. */
const LABELS_HEIGHT = 11;

/** `value` with a minus sign rather than a hyphen. */
function signed(value: string): string {
  return value.replace("-", "−");
}

/** A whole count with its noun, singular or plural: "1 join", "2 joins". */
function counted(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/**
 * Draw into `svg` the bins `from` to `to` (excluded) of `bins`, side by side across the
 * whole width, their heights scaled by the square root of the count so that a lone value
 * beside a crowded bin still shows; a bin is in livre's colour where the threshold joins
 * it. Vertical lines mark `cuts`, values on the axis. `labels` go under the left and right
 * ends.
 */
function drawBins(
  svg: SVGSVGElement,
  bins: Bins,
  [from, to]: [number, number],
  joins: (value: number) => boolean,
  cuts: number[],
  [left, right]: [string, string],
): void {
  const { axis, counts } = bins;
  const fullest = Math.max(1, ...counts);
  const width = (axis.max - axis.min) / counts.length;
  const shown = to - from;
  // Of the shown part of the axis, as a percentage of the svg's width.
  const start = axis.min + from * width;
  const at = (value: number) => ((value - start) / (shown * width)) * 100;
  const children: SVGElement[] = [];
  for (let index = from; index < to; index++) {
    const count = counts[index] ?? 0;
    const low = axis.min + index * width;
    const high = low + width;
    const beyond =
      (index === 0 && bins.below > 0) || (index === counts.length - 1 && bins.above > 0);
    const height = count === 0 ? 0 : Math.max(1.5, BARS_HEIGHT * Math.sqrt(count / fullest));
    const bar = svgElement("rect", {
      x: `${at(low) + 0.4}%`,
      width: `${Math.max(0, at(high) - at(low) - 0.8)}%`,
      y: BARS_HEIGHT - height,
      height,
      class: `${joins((low + high) / 2) ? "fill-livre/45" : "fill-zinc-400 dark:fill-zinc-500"}${beyond ? " opacity-50" : ""}`,
    });
    const range =
      index === 0 && bins.below > 0
        ? `up to ${fixed(high)}`
        : index === counts.length - 1 && bins.above > 0
          ? `${fixed(low)} and beyond`
          : `${fixed(low)} to ${fixed(high)}`;
    const title = svgElement("title");
    title.textContent = `${range}: ${count}`;
    bar.append(title);
    children.push(bar);
  }
  children.push(
    svgElement("line", {
      x1: "0%",
      x2: "100%",
      y1: BARS_HEIGHT + 0.5,
      y2: BARS_HEIGHT + 0.5,
      class: "stroke-zinc-300 dark:stroke-white/15",
    }),
  );
  for (const cut of cuts) {
    const x = `${Math.min(Math.max(at(cut), 0), 100)}%`;
    children.push(
      svgElement("line", {
        x1: x,
        x2: x,
        y1: -4,
        y2: BARS_HEIGHT + 3,
        "stroke-width": 1.5,
        class: "stroke-pink-600 dark:stroke-pink-300",
      }),
    );
  }
  for (const [text, x, anchor] of [
    [left, "0%", "start"],
    [right, "100%", "end"],
  ] as const) {
    if (!text) continue;
    const label = svgElement("text", {
      x,
      y: BARS_HEIGHT + LABELS_HEIGHT,
      "text-anchor": anchor,
      class: "fill-zinc-400 font-mono text-[9px] dark:fill-zinc-500",
    });
    label.textContent = text;
    children.push(label);
  }
  svg.replaceChildren(...children);
}

/** `value` with at most two decimals, minus sign included: "1.25", "−0.5". */
function fixed(value: number): string {
  return signed(String(Number(value.toFixed(2))));
}

/**
 * Build the strip into `container` from `THRESHOLDS`, starting from `thresholds`, and
 * keep `thresholds` up to date as the visitor moves a slider, types a value or resets one:
 * the object is mutated in place, then `changed` is called, at most once per animation
 * frame. `resetAll` is the button putting every threshold back to `defaults`.
 *
 * The row hovered, else the one focused from the keyboard or by typing, opens to show the
 * histogram of its measure over `layout()`, the current page's grouping, with the threshold
 * as a cut under the thumb; while the pointer drags its slider, how many boundaries flipped
 * since the pointer went down. One row at a time.
 */
export function mountThresholds(
  container: HTMLElement,
  resetAll: HTMLButtonElement,
  thresholds: Thresholds,
  defaults: Thresholds,
  layout: () => Layout | null,
  changed: () => void,
): ThresholdStrip {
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

  // Which row is open: the one dragged, else hovered, else focused.
  let hovered: Row | null = null;
  let focused: Row | null = null;
  /** The row whose slider the pointer holds, and the grouping when it went down. */
  let dragged: { row: Row; from: Layout | null } | null = null;
  let open: Row | null = null;

  const rows = THRESHOLDS.map((spec) => row(spec));
  container.replaceChildren(...rows.map(({ element }) => element));

  /** Show the current values and which differ from the defaults. */
  const sync = (except?: HTMLInputElement) => {
    const differing = new Set(changedThresholds(thresholds, defaults));
    for (const { spec, range, mirror, number, mark, reset } of rows) {
      const value = clampThreshold(thresholds[spec.field], spec);
      range.value = String(value);
      if (mirror) mirror.value = String(value);
      // The field being typed into keeps what the visitor wrote until they leave it.
      if (number !== except) number.value = value.toFixed(decimals(spec.step));
      const differs = differing.has(spec.field);
      // Invisible, not `hidden`: they keep their cells, so the slider keeps its width
      // when its value starts to differ mid-drag. Invisible, the reset leaves the tab order.
      mark.classList.toggle("invisible", !differs);
      reset.classList.toggle("invisible", !differs);
    }
    resetAll.disabled = differing.size === 0;
    if (open) draw(open);
  };

  const set = (field: ThresholdField, value: number, except?: HTMLInputElement) => {
    thresholds[field] = value;
    sync(except);
    schedule();
  };

  /** Open the row that should be, closing the others. */
  const reopen = () => {
    const next = dragged?.row ?? hovered ?? focused;
    if (next === open) return;
    open = next;
    for (const row of rows) {
      const isOpen = row === open;
      row.element.toggleAttribute("data-open", isOpen);
      row.histogram.hidden = !isOpen;
      row.summary.hidden = !isOpen;
      row.flip.hidden = !isOpen || dragged?.row !== row;
    }
    if (open) draw(open);
  };

  /** Draw `row`'s histogram, cut, summary and flip count from the current layout. */
  function draw(row: Row): void {
    const { spec, histogram, summary, flip } = row;
    const current = layout();
    const value = thresholds[spec.field];
    const line = isLineField(spec.field);
    const values = current ? measureValues(current, spec.field) : [];
    const bins = binValues(values, histogramAxis(spec), BINS);
    const svgs = [...histogram.querySelectorAll("svg")];
    const ends = (low: number, high: number): [string, string] => [
      `${bins.below > 0 && low === bins.axis.min ? "≤" : ""}${fixed(low)}`,
      `${bins.above > 0 && high === bins.axis.max ? "≥" : ""}${fixed(high)}`,
    ];

    if (spec.field === "space_gap") {
      // A run joins from `-t` on, with a space guessed past `+t`: the cut at `-t` decides.
      const joins = (along: number) => along >= -value;
      const half = BINS / 2;
      const [backwards, forwards] = svgs;
      if (backwards) {
        drawBins(backwards, bins, [0, half], joins, [-value], [ends(bins.axis.min, 0)[0], ""]);
      }
      if (forwards) drawBins(forwards, bins, [half, BINS], joins, [value], ends(0, bins.axis.max));
      const behind = values.filter((along) => along < -value).length;
      const past = splitByCut(values, value).over;
      summary.textContent = current
        ? `${counted(values.length, "run gap")} on this page: ${behind} under ${fixed(-value)}, ${values.length - behind - past} between, ${past} over ${fixed(value)}`
        : "livre did not group this page";
    } else {
      const joins = (measure: number) =>
        spec.field === "max_leading" ? measure > 0 && measure <= value : measure <= value;
      const [svg] = svgs;
      if (svg) drawBins(svg, bins, [0, BINS], joins, [value], ends(bins.axis.min, bins.axis.max));
      const { under, over } = splitByCut(values, value);
      summary.textContent = current
        ? `${counted(values.length, line ? "run gap" : "line step")} on this page: ${under} under, ${over} over`
        : "livre did not group this page";
    }

    if (dragged?.row === row) {
      const from = dragged.from;
      const changes = from && current ? flips(from, current)[line ? "runs" : "lines"] : null;
      const parts = changes
        ? [
            changes.joined > 0
              ? `${counted(changes.joined, "break")} become${changes.joined === 1 ? "s" : ""} ${changes.joined === 1 ? "a join" : "joins"}`
              : "",
            changes.broken > 0
              ? `${counted(changes.broken, "join")} become${changes.broken === 1 ? "s" : ""} ${changes.broken === 1 ? "a break" : "breaks"}`
              : "",
          ].filter(Boolean)
        : [];
      flip.textContent = `dragging: ${parts.length > 0 ? parts.join(", ") : `no ${line ? "run gap" : "line step"} flips yet`}`;
    }
  }

  function row(spec: ThresholdSpec): Row {
    const id = `threshold-${spec.param}`;
    const element = document.createElement("div");
    element.className = "threshold-row";

    const label = document.createElement("label");
    label.htmlFor = id;
    label.title = spec.title;
    label.className = "truncate text-zinc-600 dark:text-zinc-400";
    label.textContent = spec.label;

    const slider = () => {
      const input = document.createElement("input");
      input.type = "range";
      input.className = "threshold-range";
      input.title = spec.title;
      input.min = String(spec.min);
      input.max = String(spec.max);
      input.step = String(spec.step);
      return input;
    };
    const range = slider();
    range.id = id;

    // The space gap cuts its signed measure at `-t` and `+t`: a second slider, mirrored
    // left of the first, so that each cut of the histogram sits under a thumb.
    let mirror: HTMLInputElement | null = null;
    const track = document.createElement("div");
    if (spec.field === "space_gap") {
      mirror = slider();
      mirror.dir = "rtl";
      mirror.classList.add("threshold-mirror");
      mirror.title =
        "The same gap, backwards: a run starting farther back than this before the line's end starts a new line.";
      // One value, one control: the keyboard and assistive technologies use the other.
      mirror.tabIndex = -1;
      mirror.setAttribute("aria-hidden", "true");
      track.className = "grid grid-cols-2";
      track.append(mirror, range);
    } else {
      track.append(range);
    }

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

    // Under the slider, inset by half a thumb on each side as the thumb's travel is, so
    // that the axis and the track share their scale. The space gap's halves likewise.
    const histogram = document.createElement("div");
    histogram.className = `threshold-histogram ${mirror ? "grid grid-cols-2" : ""}`;
    histogram.setAttribute("aria-hidden", "true");
    for (let half = 0; half < (mirror ? 2 : 1); half++) {
      const inset = document.createElement("div");
      inset.className = "px-1.5";
      inset.append(
        svgElement("svg", {
          class: "block w-full overflow-visible",
          height: BARS_HEIGHT + LABELS_HEIGHT,
        }),
      );
      histogram.append(inset);
    }
    histogram.hidden = true;

    const summary = document.createElement("p");
    summary.className = "threshold-note text-zinc-500 tabular-nums";
    // Read out when it changes, as the slider moves.
    summary.setAttribute("aria-live", "polite");
    summary.hidden = true;
    const flip = document.createElement("p");
    flip.className = "threshold-note text-pink-700 tabular-nums dark:text-pink-300";
    flip.hidden = true;

    const parts: Row = {
      spec,
      element,
      range,
      mirror,
      number,
      mark,
      reset,
      histogram,
      summary,
      flip,
    };

    // `input`, not only `change`: the page regroups while the slider moves.
    for (const input of mirror ? [range, mirror] : [range]) {
      input.addEventListener("input", () =>
        set(spec.field, clampThreshold(input.valueAsNumber, spec)),
      );
      input.addEventListener("pointerdown", () => {
        dragged = { row: parts, from: layout() };
        parts.flip.hidden = true;
        reopen();
        parts.flip.hidden = false;
        draw(parts);
      });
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
      range.focus();
    });

    element.addEventListener("pointerenter", () => {
      hovered = parts;
      reopen();
    });
    element.addEventListener("pointerleave", () => {
      if (hovered === parts) hovered = null;
      reopen();
    });
    element.addEventListener("focusin", (event) => {
      // A slider clicked with the mouse takes focus too: only the keyboard's focus, or a
      // field being typed into, keeps the row open once the pointer leaves it.
      const target = event.target as HTMLElement;
      focused = target === number || target.matches(":focus-visible") ? parts : null;
      reopen();
    });
    element.addEventListener("focusout", (event) => {
      if (!element.contains(event.relatedTarget as Node | null) && focused === parts) {
        focused = null;
        reopen();
      }
    });

    element.append(label, track, mark, reset, number, histogram, summary, flip);
    return parts;
  }

  // On the window: the pointer may be released anywhere, a drag having left the row.
  const release = () => {
    if (!dragged) return;
    const { row } = dragged;
    dragged = null;
    row.flip.hidden = true;
    reopen();
  };
  window.addEventListener("pointerup", release);
  window.addEventListener("pointercancel", release);

  resetAll.addEventListener("click", () => {
    Object.assign(thresholds, defaults);
    sync();
    schedule();
    // The button has just disabled itself: keep the keyboard in the strip.
    rows[0]?.range.focus();
  });

  sync();
  return {
    refresh() {
      if (open) draw(open);
    },
  };
}
