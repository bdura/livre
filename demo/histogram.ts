// What the threshold strip's histograms show, free of the DOM so that Node can test it:
// each threshold's measure over a page's boundaries, binned over its slider's range, and
// how many boundaries flip between two groupings of the same page.

import type { Boundary, Layout, LineStep, RunGap } from "./pkg/livre_wasm.js";
import type { ThresholdField, ThresholdSpec } from "./thresholds.js";

/** The fields whose measure is a run gap, between a line and the next run. */
const LINE_FIELDS: readonly ThresholdField[] = ["baseline_tolerance", "space_gap", "column_gap"];

/** Whether `field` bounds the line rule, between runs, rather than the paragraph rule. */
export function isLineField(field: ThresholdField): boolean {
  return LINE_FIELDS.includes(field);
}

/** The measure of a boundary that has one: not the page's first, nor an unmeasurable one. */
function measured<M>(boundary: Boundary<M>): M[] {
  return boundary.kind === "measured" ? [boundary] : [];
}

/** Every run gap of `layout` that was measured: lines' `before`s and joints alike. */
function runGaps(layout: Layout): RunGap[] {
  return layout.lines.flatMap((line) => [
    ...measured(line.before),
    ...line.joints.map(({ gap }) => gap),
  ]);
}

/** Every line step of `layout` that was measured: paragraphs' `before`s and joints alike. */
function lineSteps(layout: Layout): LineStep[] {
  return layout.paragraphs.flatMap((paragraph) => [
    ...measured(paragraph.before),
    ...paragraph.joints,
  ]);
}

/**
 * The values `field` is compared with on `layout`'s boundaries, joins and breaks alike, in
 * content stream order. Each is what the rule bounds: `|across|` for the baseline, `along`
 * signed for the space gap (the rule cuts it at both `-t` and `+t`), `along` past the line's
 * end for the column gap (a gap behind it is never the column gap's to decide), `|along|`
 * for the alignment, `below` for the leading, the relative size difference for the size.
 */
export function measureValues(layout: Layout, field: ThresholdField): number[] {
  switch (field) {
    case "baseline_tolerance":
      return runGaps(layout).map(({ across }) => Math.abs(across));
    case "space_gap":
      return runGaps(layout).map(({ along }) => along);
    case "column_gap":
      return runGaps(layout).flatMap(({ along }) => (along > 0 ? [along] : []));
    case "alignment_tolerance":
      return lineSteps(layout).map(({ along }) => Math.abs(along));
    case "max_leading":
      return lineSteps(layout).map(({ below }) => below);
    case "size_tolerance":
      return lineSteps(layout).map(({ size }) => size);
  }
}

/** The values a histogram spans, from `min` to `max`. */
export interface Axis {
  min: number;
  max: number;
}

/**
 * The axis of `spec`'s histogram: its slider's range, but for the space gap, whose
 * measure is signed: from minus to plus its maximum.
 */
export function histogramAxis({ field, min, max }: ThresholdSpec): Axis {
  return field === "space_gap" ? { min: -max, max } : { min, max };
}

/** Values counted into equal bins over an axis. */
export interface Bins {
  axis: Axis;
  /** How many values each bin holds, from the axis' `min` to its `max`. */
  counts: number[];
  /** How many of the first bin's values lie below the axis: that bin reads "and beyond". */
  below: number;
  /** How many of the last bin's values lie above the axis: that bin reads "and beyond". */
  above: number;
}

/**
 * `values` counted into `count` equal bins over `axis`. A bin holds its lower end; the last
 * holds `max` too. Values outside the axis go to the end bin on their side, so the counts
 * sum to the number of values. `count` is at least 1.
 */
export function binValues(values: readonly number[], axis: Axis, count: number): Bins {
  const bins = Math.max(1, Math.floor(count));
  const counts = new Array<number>(bins).fill(0);
  const width = (axis.max - axis.min) / bins;
  let below = 0;
  let above = 0;
  for (const value of values) {
    if (value < axis.min) below++;
    else if (value > axis.max) above++;
    const index = width > 0 ? Math.floor((value - axis.min) / width) : 0;
    counts[Math.min(Math.max(index, 0), bins - 1)]!++;
  }
  return { axis, counts, below, above };
}

/** How many values lie at or under a cut, and how many over it. */
export interface Split {
  under: number;
  over: number;
}

/**
 * How `values` fall either side of `cut`. A value equal to the cut is under it: every rule
 * joins at its threshold, not past it.
 */
export function splitByCut(values: readonly number[], cut: number): Split {
  const under = values.filter((value) => value <= cut).length;
  return { under, over: values.length - under };
}

/** How many boundaries changed between two groupings, each way. */
export interface Flip {
  /** Breaks that became joins. */
  joined: number;
  /** Joins that became breaks. */
  broken: number;
}

/** The boundaries flipped between two groupings, between runs and between lines. */
export interface Flips {
  /** Between runs: the line rule's decisions. */
  runs: Flip;
  /** Between lines: the paragraph rule's decisions. */
  lines: Flip;
}

/**
 * Each boundary of a level, named by the runs either side (the last before, the first
 * after), mapped to whether it joins. `groups` are the level's groups in order, each as
 * the runs or lines it holds; `ends` gives a member's first and last runs.
 */
function boundaries(
  groups: readonly (readonly number[])[],
  ends: (member: number) => [number, number] | null,
): Map<string, boolean> {
  const joins = new Map<string, boolean>();
  let previous: number | null = null;
  for (const members of groups) {
    members.forEach((member, position) => {
      const span = ends(member);
      if (!span) return;
      if (previous !== null) joins.set(`${previous}|${span[0]}`, position > 0);
      previous = span[1];
    });
  }
  return joins;
}

/** Whether each run boundary of `layout` joins, by the runs either side. */
function runBoundaries(layout: Layout): Map<string, boolean> {
  return boundaries(
    layout.lines.map(({ runs }) => runs),
    (run) => [run, run],
  );
}

/** Whether each line boundary of `layout` joins, by the runs either side. */
function lineBoundaries(layout: Layout): Map<string, boolean> {
  return boundaries(
    layout.paragraphs.map(({ lines }) => lines),
    (line) => {
      const runs = layout.lines[line]?.runs ?? [];
      const first = runs[0];
      const last = runs[runs.length - 1];
      return first === undefined || last === undefined ? null : [first, last];
    },
  );
}

/** The boundaries of `before` that `after` decides the other way, counted each way. */
function flipsOf(before: Map<string, boolean>, after: Map<string, boolean>): Flip {
  const flip: Flip = { joined: 0, broken: 0 };
  for (const [key, joined] of before) {
    const now = after.get(key);
    // A boundary present in only one grouping, between lines that the other regrouped,
    // is not a decision of this level that changed.
    if (now === undefined || now === joined) continue;
    if (now) flip.joined++;
    else flip.broken++;
  }
  return flip;
}

/**
 * The boundaries that flip from `before` to `after`, two groupings of the same page. A
 * boundary is named by the runs either side, so lines that were regrouped in between still
 * compare: a line boundary counts only where both groupings have one.
 */
export function flips(before: Layout, after: Layout): Flips {
  return {
    runs: flipsOf(runBoundaries(before), runBoundaries(after)),
    lines: flipsOf(lineBoundaries(before), lineBoundaries(after)),
  };
}
