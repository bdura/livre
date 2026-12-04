// What the level switch outlines on the PDF and how it cuts the panel's text, free of the
// DOM so that Node can test it.
//
// `livre-layout` gives each line its baseline, from `start` to `end`, and `up`, the size
// of its first run as drawn. A line is outlined as the parallelogram those span, so a
// rotated or skewed line keeps its slant. A paragraph is outlined as the upright
// rectangle around its lines, drawn in the viewport so that it stays upright on screen
// whatever the page's rotation.

import type { Layout, Line, Run } from "./pkg/livre_wasm.js";
import type { Corners, Point } from "./run-geometry.js";

/** What the overlay outlines and how the panel cuts the text. */
export type Level = "runs" | "lines" | "paragraphs";

export const LEVELS: readonly Level[] = ["runs", "lines", "paragraphs"];

/** Whether `value` names a level, as a radio button of the switch carries it. */
export function isLevel(value: string): value is Level {
  return (LEVELS as readonly string[]).includes(value);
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

/** Where a run sits in a layout: the indices of its line and of that line's paragraph. */
export interface RunPlace {
  line: number;
  paragraph: number;
}

/**
 * The line and paragraph of each run of `layout`, by the run's index in the page's runs.
 * A run in no line has no entry.
 */
export function runPlaces(layout: Layout): Map<number, RunPlace> {
  const places = new Map<number, RunPlace>();
  layout.paragraphs.forEach((paragraph, paragraphIndex) => {
    for (const lineIndex of paragraph.lines) {
      for (const run of layout.lines[lineIndex]?.runs ?? []) {
        places.set(run, { line: lineIndex, paragraph: paragraphIndex });
      }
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

/** The line and paragraph of `run`, an index into the page's runs, or null if no line holds it. */
export function runPlace(layout: Layout, run: number): RunPlace | null {
  for (const [paragraph, { lines }] of layout.paragraphs.entries()) {
    for (const line of lines) {
      if (layout.lines[line]?.runs.includes(run)) return { line, paragraph };
    }
  }
  return null;
}

/**
 * The index of the group at `level` holding `run`: into `layout.lines` or
 * `layout.paragraphs`, and at the runs level the run itself. Null if no line holds it.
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
