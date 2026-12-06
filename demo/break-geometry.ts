// What a boundary measured, as the page draws it over the PDF, free of the DOM so that Node
// can test it.
//
// livre-layout measures a boundary as an offset between two points, projected on the
// earlier side's frame: its advance direction, its normal (`up` made unit) and its drawn
// size, the length of `up`. A line step goes from the earlier line's `start` to the later
// line's `start`, in the earlier line's frame; a run gap goes from the earlier run's `end`
// to the later run's `start`, in the earlier run's frame. The offset is drawn as two legs
// meeting at a corner: across, along the normal from the first point, then along, from the
// corner to the second point. The labels show livre-layout's values; the legs are
// recomputed here from the geometry, and the page's tests check that the two agree.

import { boundaryBefore, previousInParagraphs, runPlace, type Level } from "./levels.js";
import type { Layout, Line, Run } from "./pkg/livre_wasm.js";
import type { Point } from "./run-geometry.js";

type Vector = Run["up"];

/** One leg of a measured offset, in default user space, with the value livre-layout gave it. */
export interface Leg {
  from: Point;
  to: Point;
  /** The measure's name, as livre-layout's DTO calls it: `along`, `below` or `across`. */
  name: "along" | "below" | "across";
  /** livre-layout's value, a signed fraction of the frame's size. */
  value: number;
}

/** The frame a boundary is measured in: unit advance and normal, and the drawn size. */
export interface Frame {
  advance: Vector;
  normal: Vector;
  size: number;
}

/**
 * A measured boundary as drawn, in default user space: `from`, the earlier side's point,
 * `to`, the later side's, and `corner`, where the across leg from `from` meets the along
 * leg to `to`.
 */
export interface BreakGeometry {
  from: Point;
  corner: Point;
  to: Point;
  frame: Frame;
  /** From `from` to `corner`, along the frame's normal. */
  across: Leg;
  /** From `corner` to `to`: along the advance direction whenever it is square to `up`. */
  along: Leg;
}

type LineGeometry = Pick<Line, "start" | "end" | "up">;
type RunGeometry = Pick<Run, "start" | "end" | "up" | "across">;

/**
 * The frame of text drawn from `start` to `end` with vector `up`, advancing along
 * `fallback` when `start` and `end` coincide, as livre-layout's `Frame::new` builds it;
 * null when it has no drawn size or no advance direction.
 */
export function frameOf(start: Vector, end: Vector, up: Vector, fallback: Vector): Frame | null {
  const normal = unit(up);
  const advance = unit(difference(start, end)) ?? unit(fallback);
  if (!normal || !advance) return null;
  return { advance, normal, size: Math.hypot(up.x, up.y) };
}

/** The frame of a line: at a right angle to its `up`, clockwise, when it does not advance. */
export function lineFrame({ start, end, up }: LineGeometry): Frame | null {
  // Clockwise from `up`: the advance direction of upright text is to the right of its `up`.
  return frameOf(start, end, up, { x: up.y, y: -up.x });
}

/** The frame of a run: along its `across` when it does not advance. */
export function runFrame({ start, end, up, across }: RunGeometry): Frame | null {
  return frameOf(start, end, up, across);
}

/**
 * The step from `earlier`'s start to `later`'s, labelled with livre-layout's `along` and
 * `below`; null when `earlier` has no frame.
 */
export function lineStepGeometry(
  earlier: LineGeometry,
  later: Pick<Line, "start">,
  { along, below }: { along: number; below: number },
): BreakGeometry | null {
  const frame = lineFrame(earlier);
  return frame && legs(earlier.start, later.start, frame, "below", below, along);
}

/**
 * The gap from `earlier`'s end to `later`'s start, labelled with livre-layout's `along`
 * and `across`; null when `earlier` has no frame.
 */
export function runGapGeometry(
  earlier: RunGeometry,
  later: Pick<Run, "start">,
  { along, across }: { along: number; across: number },
): BreakGeometry | null {
  const frame = runFrame(earlier);
  return frame && legs(earlier.end, later.start, frame, "across", across, along);
}

/**
 * The two legs from `from` to `to` in `frame`: across first, its length the offset's
 * component along the normal, then along, from the corner to `to`.
 */
function legs(
  from: Vector,
  to: Vector,
  frame: Frame,
  acrossName: "below" | "across",
  acrossValue: number,
  alongValue: number,
): BreakGeometry {
  const offset = difference(from, to);
  const up = dot(offset, frame.normal);
  const corner: Point = [from.x + frame.normal.x * up, from.y + frame.normal.y * up];
  const start: Point = [from.x, from.y];
  const end: Point = [to.x, to.y];
  return {
    from: start,
    corner,
    to: end,
    frame,
    across: { from: start, to: corner, name: acrossName, value: acrossValue },
    along: { from: corner, to: end, name: "along", value: alongValue },
  };
}

/**
 * The geometry of the boundary before `run` at `level`, as `boundaryBefore` finds it: at
 * the runs level the gap from the run before it, else the step from the line before the
 * line it starts. Null when that boundary is the page's first, was not measured, or its
 * earlier side has no frame. `runs` are the page's runs, as `layout` indexes them.
 */
export function boundaryGeometry(
  layout: Layout,
  runs: readonly RunGeometry[],
  level: Level,
  run: number,
): BreakGeometry | null {
  const view = boundaryBefore(layout, level, run);
  if (!view?.groups || view.boundary.kind !== "measured") return null;
  const measure = view.boundary;
  if (!("below" in measure)) {
    const earlier = runs[view.groups[0]];
    const later = runs[run];
    return earlier && later ? runGapGeometry(earlier, later, measure) : null;
  }
  // The paragraph rule measured from the line before with text, blank lines skipped.
  const line = runPlace(layout, run)?.line;
  const above = line === undefined ? null : previousInParagraphs(layout, line);
  const earlier = above === null ? undefined : layout.lines[above];
  const later = line === undefined ? undefined : layout.lines[line];
  return earlier && later ? lineStepGeometry(earlier, later, measure) : null;
}

function difference(from: Vector, to: Vector): Vector {
  return { x: to.x - from.x, y: to.y - from.y };
}

function dot(a: Vector, b: Vector): number {
  return a.x * b.x + a.y * b.y;
}

/** `v` scaled to length one, or null when it has no direction: zero, or not finite. */
function unit(v: Vector): Vector | null {
  const length = Math.hypot(v.x, v.y);
  return Number.isFinite(length) && length > 0 ? { x: v.x / length, y: v.y / length } : null;
}
