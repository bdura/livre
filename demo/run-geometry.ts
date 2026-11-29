// The shape of a run's markers in default user space, free of the DOM so that Node can
// test it.
//
// livre gives each run its baseline, from `start` to `end`, and two vectors sizing its
// glyphs as drawn: `up`, the font size along their vertical axis, and `across`, along their
// horizontal one. Both went through the text matrix and the CTM, so boxes follow scaled,
// rotated and skewed text alike. They span the font size, not the glyphs' real extent:
// compare widths and baselines with the pdf.js boxes, not heights.

import type { Page } from "./pkg/livre_wasm.js";

export type Point = [number, number];
/** A run box, start edge first: corners 0 and 3 lie on the start edge, 1 and 2 on the end edge. */
export type Corners = [Point, Point, Point, Point];

type Run = Page["text_objects"][number]["runs"][number];
type Vector = Run["up"];
type Geometry = Pick<Run, "start" | "end" | "up" | "across"> & {
  characters: { start: Run["start"] }[];
};

/**
 * Whether `run` is written vertically: whether it advances along `up` rather than along
 * `across`. Read from the vectors rather than the page axes, so a horizontal run turned a
 * quarter still counts as horizontal. A run that does not advance counts as horizontal.
 */
export function isVertical({ start, end, up, across }: Omit<Geometry, "characters">): boolean {
  const advance = { x: end.x - start.x, y: end.y - start.y };
  // How far the advance strays from each axis, relative to the axis' length.
  const offAxis = (axis: Vector) => Math.abs(cross(advance, axis)) / Math.hypot(axis.x, axis.y);
  return offAxis(up) < offAxis(across);
}

/**
 * A run's box in user space. A horizontal run's box goes `up` from its baseline. A
 * vertical run's glyphs are centred on the line through its start and end
 * (ISO 32000-2, 9.7.4.3, the default position vector), so its box spans `across` around
 * that line.
 */
export function runCorners(run: Omit<Geometry, "characters">): Corners {
  const { start, end, up, across } = run;
  if (isVertical(run)) {
    const half = scale(across, 1 / 2);
    return [
      offset(start, scale(half, -1)),
      offset(end, scale(half, -1)),
      offset(end, half),
      offset(start, half),
    ];
  }
  return [offset(start, zero), offset(end, zero), offset(end, up), offset(start, up)];
}

/**
 * A tick at each character's start, in user space: a quarter of the font size marks it
 * without hiding the glyphs, across the direction of advance, `up` for a horizontal run
 * and `across` for a vertical one.
 */
export function runTicks(run: Geometry): [Point, Point][] {
  const tick = scale(isVertical(run) ? run.across : run.up, 1 / 4);
  return run.characters.map(({ start }) => [offset(start, zero), offset(start, tick)]);
}

const zero: Vector = { x: 0, y: 0 };

function offset({ x, y }: Run["start"], by: Vector): Point {
  return [x + by.x, y + by.y];
}

function scale({ x, y }: Vector, factor: number): Vector {
  return { x: x * factor, y: y * factor };
}

function cross(a: Vector, b: Vector): number {
  return a.x * b.y - a.y * b.x;
}

/** The font size as drawn on the page: the length of `up`, whatever the `Tf` operand. */
export function drawnSize({ up }: Pick<Run, "up">): number {
  return Math.hypot(up.x, up.y);
}
