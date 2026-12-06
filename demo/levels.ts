// What the level switch outlines on the PDF and how it cuts the panel's text, free of the
// DOM so that Node can test it.
//
// `livre-layout` gives each line its baseline, from `start` to `end`, and `up`, that of
// its run with the largest drawn size, the first one on a tie. A line is outlined as the
// parallelogram those span, so a rotated or skewed line keeps its slant. A paragraph is
// outlined as the upright rectangle around its lines, drawn in the viewport so that it
// stays upright on screen whatever the page's rotation.
//
// A boundary, between two runs or two lines, reads as a table of its measures against
// their thresholds and a label naming the conditions it failed; a tally counts a page's
// breaks by failed condition. Pass and fail always come from the `failed` list
// livre-layout returned with the measure: no comparison is redone here.

import type {
  Boundary,
  Layout,
  Line,
  LineCondition,
  LineStep,
  ParagraphCondition,
  Run,
  RunGap,
  Thresholds,
} from "./pkg/livre_wasm.js";
import { type Corners, type Point, runCorners } from "./run-geometry.js";

/** What the overlay outlines and how the panel cuts the text. */
export type Level = "runs" | "lines" | "paragraphs";

/** Every level, in the order of the switch's radio buttons: finest first. */
export const LEVELS: readonly Level[] = ["runs", "lines", "paragraphs"];

/** Whether `value` names a level, as a radio button of the switch carries it. */
export function isLevel(value: string): value is Level {
  return (LEVELS as readonly string[]).includes(value);
}

/** The level the switch starts on, and that the address leaves out. */
export const DEFAULT_LEVEL: Level = "paragraphs";

/** The level named by `params`' `level`, or `fallback` when absent or not a level. */
export function readLevel(params: URLSearchParams, fallback: Level): Level {
  const value = params.get("level") ?? "";
  return isLevel(value) ? value : fallback;
}

/** Set `params`' `level` to `level`, or delete it when `level` is `fallback`. */
export function writeLevel(params: URLSearchParams, level: Level, fallback: Level): void {
  if (level === fallback) params.delete("level");
  else params.set("level", level);
}

/** Maps a point of default user space to the viewport, as `convertToViewportPoint` does. */
export type ToViewport = (x: number, y: number) => Point;

/** An upright rectangle in viewport coordinates, as an SVG `<rect>` takes it. */
export interface Rect {
  x: number;
  y: number;
  width: number;
  height: number;
}

type LineGeometry = Pick<Line, "start" | "end" | "up">;

/**
 * A line's shape in default user space: `start`, `end`, `end + up`, `start + up`. Start
 * edge first, as `runCorners` orders a run's box.
 */
export function lineCorners({ start, end, up }: LineGeometry): Corners {
  return [
    [start.x, start.y],
    [end.x, end.y],
    [end.x + up.x, end.y + up.y],
    [start.x + up.x, start.y + up.y],
  ];
}

/**
 * The upright rectangle around the corners of `lines`' shapes once mapped by
 * `toViewport`. Empty `lines` give an empty rectangle at the origin.
 */
export function paragraphRect(lines: LineGeometry[], toViewport: ToViewport): Rect {
  const corners = lines.flatMap((line) => lineCorners(line).map(([x, y]) => toViewport(x, y)));
  if (corners.length === 0) return { x: 0, y: 0, width: 0, height: 0 };
  const xs = corners.map(([x]) => x);
  const ys = corners.map(([, y]) => y);
  const x = Math.min(...xs);
  const y = Math.min(...ys);
  return { x, y, width: Math.max(...xs) - x, height: Math.max(...ys) - y };
}

/** The outlines of a page's layout, in the order of `layout.lines` and `layout.paragraphs`. */
export interface LayoutShapes {
  /** Each line's shape, mapped to the viewport. */
  lines: Corners[];
  /** Each paragraph's upright rectangle, in the viewport. */
  paragraphs: Rect[];
}

/** Every line's and paragraph's outline of `layout`, mapped by `toViewport`. */
export function layoutShapes(layout: Layout, toViewport: ToViewport): LayoutShapes {
  return {
    lines: layout.lines.map(
      (line) => lineCorners(line).map(([x, y]) => toViewport(x, y)) as Corners,
    ),
    paragraphs: layout.paragraphs.map((paragraph) =>
      paragraphRect(
        paragraph.lines.flatMap((index) => layout.lines[index] ?? []),
        toViewport,
      ),
    ),
  };
}

/**
 * Where a run sits in a layout: the indices of its line and of that line's paragraph, null
 * for a blank line, which livre-layout leaves out of every paragraph.
 */
export interface RunPlace {
  line: number;
  paragraph: number | null;
}

/** The paragraph of each line of `layout`, by the line's index; null for a blank line. */
export function lineParagraphs(layout: Layout): (number | null)[] {
  const paragraphs: (number | null)[] = layout.lines.map(() => null);
  layout.paragraphs.forEach((paragraph, paragraphIndex) => {
    for (const line of paragraph.lines) paragraphs[line] = paragraphIndex;
  });
  return paragraphs;
}

/**
 * The line of `layout` that line `index` was measured against at the paragraph rule: the
 * last line before it that is in a paragraph, blank lines skipped. Null when there is none.
 */
export function previousInParagraphs(layout: Layout, index: number): number | null {
  for (let line = index - 1; line >= 0; line--) {
    if (!layout.lines[line]?.blank) return line;
  }
  return null;
}

/**
 * The line and paragraph of each run of `layout`, by the run's index in the page's runs.
 * A run in no line has no entry.
 */
export function runPlaces(layout: Layout): Map<number, RunPlace> {
  const places = new Map<number, RunPlace>();
  const paragraphs = lineParagraphs(layout);
  layout.lines.forEach((line, lineIndex) => {
    for (const run of line.runs) {
      places.set(run, { line: lineIndex, paragraph: paragraphs[lineIndex] ?? null });
    }
  });
  return places;
}

/**
 * A piece of a line as the panel shows it: a run's text, or a space `livre-layout` guessed
 * at `joint`, the index into the line's `joints` between `runs[joint]` and
 * `runs[joint + 1]`.
 */
export type Segment =
  { kind: "run"; run: number; text: string } | { kind: "space"; joint: number; text: " " };

/**
 * The pieces of `line` in order: each run, with a guessed space before it wherever the
 * joint before it says one was added. Their texts concatenated equal `line.text`. `runs`
 * are the page's runs, as `line.runs` indexes them; a run past their end reads as empty.
 */
export function lineSegments(
  line: Pick<Line, "runs" | "joints">,
  runs: readonly Pick<Run, "text">[],
): Segment[] {
  return line.runs.flatMap((run, position): Segment[] => {
    const segment: Segment = { kind: "run", run, text: runs[run]?.text ?? "" };
    // `joints[i]` lies between `runs[i]` and `runs[i + 1]`: the one before this run.
    return line.joints[position - 1]?.space
      ? [{ kind: "space", joint: position - 1, text: " " }, segment]
      : [segment];
  });
}

/** The text of line `index` of `layout`: its segments joined, guessed spaces included. */
function lineText(layout: Layout, runs: readonly Pick<Run, "text">[], index: number): string {
  const line = layout.lines[index];
  return line
    ? lineSegments(line, runs)
        .map((segment) => segment.text)
        .join("")
    : "";
}

/**
 * `lines` joined by a single space, none where a line already ends in whitespace or the
 * next begins with it. A hyphen at a line's end is kept: undoing it is not the demo's call.
 */
function joinLines(lines: readonly string[]): string {
  return lines.reduce((joined, line) => {
    if (joined === "" || line === "" || /\s$/.test(joined) || /^\s/.test(line)) {
      return joined + line;
    }
    return `${joined} ${line}`;
  }, "");
}

/**
 * The text of `layout` at `level`, as copied: runs one per line; lines one per
 * line with a blank line at each paragraph break; paragraphs one per line, their
 * lines joined by a space, a blank line between them. With `group`, only that
 * group of `level` (an index as `groupOf` returns), in the same format. `runs` are the
 * page's runs, as the layout indexes them. No trailing newline; an unknown group is empty.
 */
export function levelText(
  layout: Layout,
  runs: readonly Pick<Run, "text">[],
  level: Level,
  group?: number,
): string {
  const runText = (run: number) => runs[run]?.text ?? "";
  const paragraphText = (index: number) =>
    joinLines((layout.paragraphs[index]?.lines ?? []).map((line) => lineText(layout, runs, line)));

  if (group !== undefined) {
    if (level === "runs") return runPlace(layout, group) ? runText(group) : "";
    return level === "lines" ? lineText(layout, runs, group) : paragraphText(group);
  }
  if (level === "paragraphs") {
    return layout.paragraphs.map((_, index) => paragraphText(index)).join("\n\n");
  }
  if (level === "runs") {
    return layout.lines
      .flatMap((line) => line.runs)
      .map(runText)
      .join("\n");
  }
  // Blank lines are in no paragraph, so the copy leaves them out, as `join` does.
  return layout.paragraphs
    .map(({ lines }) => lines.map((line) => lineText(layout, runs, line)).join("\n"))
    .join("\n\n");
}

/**
 * The line and paragraph of `run`, an index into the page's runs, or null if no line holds
 * it. The paragraph is null when the line is blank.
 */
export function runPlace(layout: Layout, run: number): RunPlace | null {
  const line = layout.lines.findIndex((candidate) => candidate.runs.includes(run));
  if (line < 0) return null;
  const paragraph = layout.paragraphs.findIndex(({ lines }) => lines.includes(line));
  return { line, paragraph: paragraph < 0 ? null : paragraph };
}

/**
 * The index of the group at `level` holding `run`: into `layout.lines` or
 * `layout.paragraphs`, and at the runs level the run itself. Null if no line holds it, or
 * at the paragraphs level if its line is blank.
 */
export function groupOf(layout: Layout, level: Level, run: number): number | null {
  const place = runPlace(layout, run);
  if (!place) return null;
  return level === "runs" ? run : level === "lines" ? place.line : place.paragraph;
}

/**
 * The runs of group `index` at `level`, in order, as indices into the page's runs. At the
 * runs level the group is run `index` alone. Empty when there is no such group.
 */
export function groupRuns(layout: Layout, level: Level, index: number): number[] {
  if (level === "runs") return runPlace(layout, index) ? [index] : [];
  const lineRuns = (line: number) => layout.lines[line]?.runs ?? [];
  if (level === "lines") return [...lineRuns(index)];
  return (layout.paragraphs[index]?.lines ?? []).flatMap(lineRuns);
}

/** A condition of either rule, as the measures' `failed` lists name them. */
export type Condition = LineCondition | ParagraphCondition;

/** A measure between two runs or two lines, as livre-layout returns it. */
export type Measure = RunGap | LineStep;

/** What passing requires of a row's value against its threshold. */
export type Comparison = "≤" | "≥" | ">";

/**
 * One row of a measure table: a value, what the rule requires of it, and whether the
 * boundary failed that requirement.
 */
export interface MeasureRow {
  /** The measure, as the table and labels name it: `|along|` where its size is compared. */
  name: string;
  /** The value compared, or for `parallel` whether the two advance the same way. */
  value: number | boolean;
  /** Null for `parallel`, which has no threshold. */
  comparison: Comparison | null;
  /** What `value` is compared with, signed as compared; null for `parallel`. */
  threshold: number | null;
  /** Whether the measure's `failed` names this row's condition. */
  failed: boolean;
  /**
   * How far `value` lies from `threshold`, never negative: the room left on a pass, the
   * excess on a fail. Null for `parallel`. Display arithmetic only, never a decision.
   */
  margin: number | null;
}

/** A row comparing `value` with `threshold`, failed when `failed` holds `condition`. */
function compared(
  name: string,
  value: number,
  comparison: Comparison,
  threshold: number,
  failed: readonly Condition[],
  condition: Condition,
): MeasureRow {
  return {
    name,
    value,
    comparison,
    threshold,
    failed: failed.includes(condition),
    margin: Math.abs(value - threshold),
  };
}

function parallelRow({ parallel, failed }: Measure): MeasureRow {
  return {
    name: "parallel",
    value: parallel,
    comparison: null,
    threshold: null,
    failed: (failed as readonly Condition[]).includes("parallel"),
    margin: null,
  };
}

function isLineStep(measure: Measure): measure is LineStep {
  return "below" in measure;
}

/**
 * The rows of `measure`'s table under `thresholds`, one per bounded measure. A run gap:
 * `parallel`, `|across|` against the baseline tolerance, `along` against minus the space
 * gap, then against the column gap. A line step: `parallel`, `|along|` against the
 * alignment tolerance, `below` against the maximum leading (against 0 when the step failed
 * `above`), `size` against the size tolerance.
 */
export function measureRows(measure: Measure, thresholds: Thresholds): MeasureRow[] {
  if (!isLineStep(measure)) {
    const { across, along, failed } = measure;
    return [
      parallelRow(measure),
      compared(
        "|across|",
        Math.abs(across),
        "≤",
        thresholds.baseline_tolerance,
        failed,
        "baseline",
      ),
      compared("along", along, "≥", -thresholds.space_gap, failed, "behind"),
      compared("along", along, "≤", thresholds.column_gap, failed, "ahead"),
    ];
  }
  const { along, below, size, failed } = measure;
  return [
    parallelRow(measure),
    compared("|along|", Math.abs(along), "≤", thresholds.alignment_tolerance, failed, "alignment"),
    // `below` is bounded on both sides: show the side it failed, else the leading.
    failed.includes("above")
      ? compared("below", below, ">", 0, failed, "above")
      : compared("below", below, "≤", thresholds.max_leading, failed, "leading"),
    compared("size", size, "≤", thresholds.size_tolerance, failed, "size"),
  ];
}

/** The rows of a boundary's table: its measure's, none when nothing was measured. */
export function boundaryRows(boundary: Boundary<Measure>, thresholds: Thresholds): MeasureRow[] {
  return boundary.kind === "measured" ? measureRows(boundary, thresholds) : [];
}

/** `value` with two decimals and a minus sign rather than a hyphen: "2.30", "−0.50". */
export function formatMeasure(value: number): string {
  return value.toFixed(2).replace("-", "−");
}

/** What fails a comparison: the negation of what passes it. */
const NEGATED: Readonly<Record<Comparison, string>> = { "≤": ">", "≥": "<", ">": "≤" };

/** A failed row as a label reads it: "below 2.30 > 2.00", "not parallel". */
function failedLabel({ name, value, comparison, threshold }: MeasureRow): string {
  if (comparison === null || threshold === null || typeof value === "boolean") {
    return "not parallel";
  }
  return `${name} ${formatMeasure(value)} ${NEGATED[comparison]} ${formatMeasure(threshold)}`;
}

/**
 * The label of a boundary: its failed conditions with their values, joined by " · ";
 * "join" when it failed none, "unmeasurable" when nothing could be measured, and empty for
 * the page's first.
 */
export function boundaryLabel(boundary: Boundary<Measure>, thresholds: Thresholds): string {
  if (boundary.kind === "first") return "";
  if (boundary.kind === "unmeasurable") return "unmeasurable";
  const failed = boundaryRows(boundary, thresholds).filter((row) => row.failed);
  return failed.length === 0 ? "join" : failed.map(failedLabel).join(" · ");
}

/** What the tally counts a break under: a failed condition, or nothing measurable. */
export type TallyKey = Condition | "unmeasurable";

/** How the tally names each key: after the measure the condition bounds. */
export const TALLY_NAMES: Readonly<Record<TallyKey, string>> = {
  parallel: "parallel",
  baseline: "across",
  behind: "behind",
  ahead: "ahead",
  alignment: "along",
  above: "above",
  leading: "below",
  size: "size",
  unmeasurable: "unmeasurable",
};

/** One entry of a tally: the breaks of a page failing one condition. */
export interface TallyEntry {
  key: TallyKey;
  /** The group below each break counted, increasing: see `breakTally` for which groups. */
  breaks: number[];
}

/**
 * The breaks of `layout` that cut at `level`, counted by failed condition, in the order
 * the rule lists its conditions; a condition no break fails has no entry. At the lines
 * and paragraphs levels a break is a paragraph's `before`, and `breaks` index
 * `layout.paragraphs`; at the runs level it is a line's `before`, and `breaks` index
 * `layout.lines`. A break failing several conditions counts under each, so the counts may
 * sum to more than the breaks; an unmeasurable one counts under "unmeasurable".
 */
export function breakTally(layout: Layout, level: Level): TallyEntry[] {
  const befores: Boundary<Measure>[] =
    level === "runs"
      ? layout.lines.map((line) => line.before)
      : layout.paragraphs.map((paragraph) => paragraph.before);
  const order: TallyKey[] =
    level === "runs"
      ? ["parallel", "baseline", "behind", "ahead", "unmeasurable"]
      : ["parallel", "alignment", "above", "leading", "size", "unmeasurable"];
  const counted = new Map<TallyKey, number[]>(order.map((key) => [key, []]));
  befores.forEach((before, index) => {
    if (before.kind === "first") return;
    const keys: readonly TallyKey[] =
      before.kind === "unmeasurable" ? ["unmeasurable"] : before.failed;
    for (const key of keys) counted.get(key)?.push(index);
  });
  return order.flatMap((key) => {
    const breaks = counted.get(key) ?? [];
    return breaks.length === 0 ? [] : [{ key, breaks }];
  });
}

/** The boundary above a group at some level, as the panel shows it. */
export interface BoundaryView {
  /** What was measured; a join's measure is wrapped as measured, its `failed` empty. */
  boundary: Boundary<Measure>;
  /** Whether the two groups were split: a line's or a paragraph's `before`. */
  broken: boolean;
  /** At the runs level, whether a space was added at this joint; null elsewhere. */
  space: boolean | null;
  /** The groups above and below, as indices at the level; null for the page's first. */
  groups: [number, number] | null;
}

/**
 * The boundary before `run` at `level`. At the runs level, the run gap before that run:
 * a joint of its line, or the line's `before`. At the lines level, the line step before
 * the line `run` starts: a joint of its paragraph, or the paragraph's `before`. At the
 * paragraphs level, the `before` of the paragraph `run` starts. Null when `run` starts
 * no group at `level`, or lies in no line; above the runs level, also when its line is
 * blank, being in no paragraph, and the step to a line was measured from the line before
 * it with text.
 */
export function boundaryBefore(layout: Layout, level: Level, run: number): BoundaryView | null {
  const place = runPlace(layout, run);
  const line = place && layout.lines[place.line];
  if (!place || !line) return null;
  const position = line.runs.indexOf(run);

  if (level === "runs") {
    const joint = line.joints[position - 1];
    if (joint) {
      return {
        boundary: { kind: "measured", ...joint.gap },
        broken: false,
        space: joint.space,
        groups: [line.runs[position - 1] ?? run, run],
      };
    }
    const above = layout.lines[place.line - 1]?.runs.at(-1);
    return {
      boundary: line.before,
      broken: line.before.kind !== "first",
      space: null,
      groups: above === undefined ? null : [above, run],
    };
  }
  const paragraph = place.paragraph === null ? undefined : layout.paragraphs[place.paragraph];
  if (position !== 0 || place.paragraph === null || !paragraph) return null;

  const row = paragraph.lines.indexOf(place.line);
  const before = {
    boundary: paragraph.before,
    broken: paragraph.before.kind !== "first",
    space: null,
  };
  if (level === "lines") {
    const above = previousInParagraphs(layout, place.line);
    const groups: [number, number] | null = above === null ? null : [above, place.line];
    const step = paragraph.joints[row - 1];
    return step
      ? { boundary: { kind: "measured", ...step }, broken: false, space: null, groups }
      : { ...before, groups };
  }
  if (row !== 0) return null;
  const groups: [number, number] | null =
    place.paragraph === 0 ? null : [place.paragraph - 1, place.paragraph];
  return { ...before, groups };
}

/**
 * How thin a gap target may be, in viewport units (CSS pixels once rendered): a tighter
 * gap is widened to this, half on either side, so that it can still be hovered.
 */
export const GAP_MIN = 4;

/** The gap on the page between two consecutive groups, a target for their boundary. */
export interface GapTarget {
  /** The later group's first run: the boundary is `boundaryBefore(layout, level, run)`. */
  run: number;
  /** A rectangle, turned with the text, in viewport coordinates. */
  shape: Corners;
}

/** Two orthonormal directions on screen: along a line, and across it in reading order. */
interface Frame {
  along: Point;
  across: Point;
}

function dot([x1, y1]: Point, [x2, y2]: Point): number {
  return x1 * x2 + y1 * y2;
}

/**
 * The frame of `line` on screen: along its baseline, and across it away from its `up`,
 * where the next line lies. Null for a line that does not advance.
 */
function lineFrame({ start, end, up }: LineGeometry, toViewport: ToViewport): Frame | null {
  const [sx, sy] = toViewport(start.x, start.y);
  const [ex, ey] = toViewport(end.x, end.y);
  const [ux, uy] = toViewport(start.x + up.x, start.y + up.y);
  const length = Math.hypot(ex - sx, ey - sy);
  if (!(length > 0)) return null;
  const along: Point = [(ex - sx) / length, (ey - sy) / length];
  const sign = dot([-along[1], along[0]], [ux - sx, uy - sy]) > 0 ? -1 : 1;
  return { along, across: [-along[1] * sign, along[0] * sign] };
}

/** The least and greatest projection of `points` on `direction`. */
function extent(points: readonly Point[], direction: Point): [number, number] {
  const projections = points.map((point) => dot(point, direction));
  return [Math.min(...projections), Math.max(...projections)];
}

/**
 * The rectangle between `earlier` and `later`, two outlines in the viewport: across
 * `gap`, from the end of the earlier to the start of the later, at least `GAP_MIN`
 * thick; along `side`, where both outlines face each other. Null when they do not face
 * each other over at least `GAP_MIN`, or when the later does not lie after the earlier
 * along `gap` (they overlap by more than half of `GAP_MIN`, the touching allowance).
 */
function gapBetween(
  earlier: readonly Point[],
  later: readonly Point[],
  gap: Point,
  side: Point,
): Corners | null {
  let [, from] = extent(earlier, gap);
  let [to] = extent(later, gap);
  if (to < from - GAP_MIN / 2) return null;
  const [earlierStart, earlierEnd] = extent(earlier, side);
  const [laterStart, laterEnd] = extent(later, side);
  const start = Math.max(earlierStart, laterStart);
  const end = Math.min(earlierEnd, laterEnd);
  if (end - start < GAP_MIN) return null;
  if (to - from < GAP_MIN) {
    const middle = (from + to) / 2;
    [from, to] = [middle - GAP_MIN / 2, middle + GAP_MIN / 2];
  }
  const at = (across: number, along: number): Point => [
    gap[0] * across + side[0] * along,
    gap[1] * across + side[1] * along,
  ];
  return [at(from, start), at(from, end), at(to, end), at(to, start)];
}

/**
 * The gaps on the page between consecutive groups of `layout` at `level`, each a target
 * for the boundary before the later group, mapped by `toViewport`. `runs` are the page's
 * runs, as the layout indexes them; only the runs level reads them.
 *
 * At the lines level, between a line's baseline and the next line's top edge; at the
 * paragraphs level, between two paragraphs' rectangles; across the earlier line or the
 * earlier paragraph's last line, as wide as both groups face each other. At the runs
 * level, between two runs of a line, as tall as both face each other.
 *
 * Skipped: a boundary whose groups are not adjacent on the page, the later one not after
 * the earlier in reading direction (a column jump, a paragraph above the previous one) or
 * the two not facing each other; at the runs level, the `before` of a line, from the last
 * run of the line above; and any boundary next to a line that does not advance. At the
 * lines level, a blank line has no gap: the gap above a line is from the line before it
 * with text, as the paragraph rule measured it.
 */
export function gapTargets(
  layout: Layout,
  runs: readonly Pick<Run, "start" | "end" | "up" | "across">[],
  level: Level,
  toViewport: ToViewport,
): GapTarget[] {
  const mapped = (corners: Corners) => corners.map(([x, y]) => toViewport(x, y));
  const targets: GapTarget[] = [];
  const add = (run: number | undefined, shape: Corners | null) => {
    if (run !== undefined && shape) targets.push({ run, shape });
  };

  if (level === "runs") {
    for (const line of layout.lines) {
      const frame = lineFrame(line, toViewport);
      if (!frame) continue;
      const boxes = line.runs.map((run) => {
        const geometry = runs[run];
        return geometry ? mapped(runCorners(geometry)) : null;
      });
      line.runs.forEach((run, position) => {
        const [earlier, later] = [boxes[position - 1], boxes[position]];
        if (earlier && later) add(run, gapBetween(earlier, later, frame.along, frame.across));
      });
    }
    return targets;
  }

  if (level === "lines") {
    // Between lines with text: the step to a line was measured from the one before it with
    // text, and a blank line starts no boundary of the paragraph rule.
    layout.lines.forEach((line, index) => {
      if (line.blank) return;
      const above = previousInParagraphs(layout, index);
      const previous = above === null ? undefined : layout.lines[above];
      const frame = previous && lineFrame(previous, toViewport);
      if (!previous || !frame) return;
      const shape = gapBetween(
        mapped(lineCorners(previous)),
        mapped(lineCorners(line)),
        frame.across,
        frame.along,
      );
      add(line.runs[0], shape);
    });
    return targets;
  }

  const { paragraphs } = layoutShapes(layout, toViewport);
  const corners = ({ x, y, width, height }: Rect): Point[] => [
    [x, y],
    [x + width, y],
    [x + width, y + height],
    [x, y + height],
  ];
  layout.paragraphs.forEach((paragraph, index) => {
    const [previous, rect] = [paragraphs[index - 1], paragraphs[index]];
    const last = layout.paragraphs[index - 1]?.lines.at(-1);
    const lastLine = last === undefined ? undefined : layout.lines[last];
    const frame = lastLine && lineFrame(lastLine, toViewport);
    const first = paragraph.lines[0];
    const run = first === undefined ? undefined : layout.lines[first]?.runs[0];
    if (!previous || !rect || !frame) return;
    add(run, gapBetween(corners(previous), corners(rect), frame.across, frame.along));
  });
  return targets;
}
