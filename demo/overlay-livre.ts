// livre's layer: what livre extracted, drawn over the pdf.js render.
//
// livre knows where each shown string starts and ends, from the font widths, and the font
// size as drawn. So each run is a box from its start to its end, one font size tall, with a
// dot at its baseline origin and a tick at each character's start, to compare glyph by
// glyph with the pdf.js render. Each text object also gets a hull around its runs' boxes,
// shown only while the inspector highlights it: Word exports split a line into many small
// text objects, whose hulls would otherwise cover the page in overlapping frames.
// `run-geometry.ts` shapes the boxes and ticks.
//
// Above it all, while a boundary is active, the layer draws what it measured, shaped by
// `break-geometry.ts`: `drawMeasure`.
//
// Behind the runs, the layer outlines `livre-layout`'s lines and paragraphs, shaped by
// `levels.ts`. All are drawn whatever the level: a `level-*` class on the <svg> picks
// which show, so switching level draws nothing. Between the outlines and the runs lie the
// gaps between consecutive groups of every level, transparent targets for the boundaries
// between them, shaped by `levels.ts` too and picked by the same class.

import type { Layout, Page } from "./pkg/livre_wasm.js";
import type { PageViewport } from "./pdfjs.js";
import type { BreakGeometry, Leg } from "./break-geometry.js";
import {
  formatMeasure,
  gapTargets,
  LEVELS,
  layoutShapes,
  runPlaces,
  type RunPlace,
  type ToViewport,
} from "./levels.js";
import { type Corners, type Point, runCorners, runTicks } from "./run-geometry.js";
import { element } from "./svg.js";

/**
 * Replace the `<g class="livre">` in `svg` with livre's markers for `page` and the
 * outlines of `layout`, its grouping, if any.
 *
 * `page` may be partial when it has an error. `viewport` is the pdf.js `PageViewport`
 * the page was rendered with; points go through `convertToViewportPoint`, so rotation,
 * crop box and scale apply to both overlays alike. A page with no runs yields an empty
 * group.
 *
 * Each run's group carries `data-run`, its index in `page.runs`, and `data-object`, its
 * `text_object`; each hull carries `data-object`. With a layout, each line's
 * `<polygon class="line">` carries `data-line`, its index in `layout.lines`, each
 * paragraph's `<rect class="paragraph">` carries `data-paragraph`, its index in
 * `layout.paragraphs`, and each run's group carries both for its line and paragraph.
 * Each gap target, a transparent `<polygon class="gap">`, carries `data-boundary`,
 * `<level>:<run>`, naming the boundary before group-start `run` at that level.
 * The page reads them to show a run in its inspector and to highlight a hull.
 */
export function drawLivreLayer(
  svg: SVGSVGElement,
  page: Page,
  viewport: PageViewport,
  layout: Layout | null,
): SVGGElement {
  const previous = svg.querySelector(":scope > g.livre");
  const layer = element("g", { class: "livre" });
  const toViewport = (x: number, y: number) => viewport.convertToViewportPoint(x, y);
  const places = layout ? runPlaces(layout) : new Map<number, RunPlace>();

  const hulls = new Map<number, Bounds>();
  page.runs.forEach((run, runIndex) => {
    const corners = runCorners(run);
    const viewportCorners = corners.map(([x, y]) =>
      viewport.convertToViewportPoint(x, y),
    ) as Corners;
    let box = hulls.get(run.text_object);
    if (!box) hulls.set(run.text_object, (box = new Bounds()));
    for (const corner of viewportCorners) box.add(...corner);
    const ticks = runTicks(run).map(([[x1, y1], [x2, y2]]): [Point, Point] => [
      viewport.convertToViewportPoint(x1, y1),
      viewport.convertToViewportPoint(x2, y2),
    ]);
    const origin = viewport.convertToViewportPoint(run.start.x, run.start.y);
    const marker = runMarker(viewportCorners, origin, ticks, run.text_object, runIndex);
    const place = places.get(runIndex);
    if (place) {
      marker.dataset.line = String(place.line);
      if (place.paragraph !== null) marker.dataset.paragraph = String(place.paragraph);
    }
    layer.append(marker);
  });
  // Behind the markers, so they never take their pointer events; paragraphs behind lines,
  // and the gaps above both, so that a gap wins over the outlines it touches.
  const outlines = layout ? layoutShapes(layout, toViewport) : { lines: [], paragraphs: [] };
  const gaps = layout
    ? LEVELS.flatMap((level) =>
        gapTargets(layout, page.runs, level, toViewport).map(({ run, shape }) =>
          element("polygon", {
            class: "gap",
            points: shape.map(([x, y]) => `${x},${y}`).join(" "),
            "data-boundary": `${level}:${run}`,
          }),
        ),
      )
    : [];
  layer.prepend(
    ...outlines.paragraphs.map(({ x, y, width, height }, index) =>
      element("rect", { class: "paragraph", x, y, width, height, "data-paragraph": index }),
    ),
    ...outlines.lines.map((corners, index) =>
      element("polygon", {
        // A blank line is in no paragraph: drawn apart, at the paragraphs level too.
        class: layout?.lines[index]?.blank ? "line blank" : "line",
        points: corners.map(([x, y]) => `${x},${y}`).join(" "),
        "data-line": index,
      }),
    ),
    ...[...hulls].map(([object, box]) =>
      element("rect", {
        class: "hull",
        x: box.xmin,
        y: box.ymin,
        width: box.xmax - box.xmin,
        height: box.ymax - box.ymin,
        "data-object": object,
      }),
    ),
    ...gaps,
  );

  // In place of the previous layer, so a regrouped page keeps its order with pdf.js's.
  if (previous) previous.replaceWith(layer);
  else svg.append(layer);
  drawn.set(svg, { layer, toViewport });
  return layer;
}

/**
 * A run's box through `corners`, a dot at its `origin`, and a tick from each pair of
 * `ticks`. All in viewport coordinates.
 */
function runMarker(
  corners: Corners,
  origin: Point,
  ticks: [Point, Point][],
  objectIndex: number,
  runIndex: number,
): SVGGElement {
  const [[bx, by], , , [tx, ty]] = corners;
  const [ox, oy] = origin;
  const group = element("g", { class: "run", "data-object": objectIndex, "data-run": runIndex });
  group.append(
    element("polygon", { class: "box", points: corners.map(([x, y]) => `${x},${y}`).join(" ") }),
    // An invisible, wider stroke on the start edge, so a run that does not advance (a
    // composite font) can still be hovered without pixel precision.
    element("line", { class: "hit", x1: bx, y1: by, x2: tx, y2: ty }),
    ...ticks.map(([[x1, y1], [x2, y2]]) => element("line", { class: "tick", x1, y1, x2, y2 })),
    element("circle", { cx: ox, cy: oy, r: 2 }),
  );
  return group;
}

class Bounds {
  xmin = Infinity;
  ymin = Infinity;
  xmax = -Infinity;
  ymax = -Infinity;

  add(x: number, y: number): void {
    this.xmin = Math.min(this.xmin, x);
    this.ymin = Math.min(this.ymin, y);
    this.xmax = Math.max(this.xmax, x);
    this.ymax = Math.max(this.ymax, y);
  }
}

/** livre's layer last drawn into each <svg>, and how it maps user space to the viewport. */
const drawn = new WeakMap<SVGSVGElement, { layer: SVGGElement; toViewport: ToViewport }>();

/** How far a label sits from the point it labels, in viewport units: CSS pixels once rendered. */
const LABEL_GAP = 6;

/**
 * Draw `geometry`, a boundary's measured offset, as `<g class="measure">` at the top of
 * livre's layer in `svg`: a dot on each point, each leg as an arrow, and a label per leg
 * with livre-layout's value; or remove it when `geometry` is null. The points go through
 * the viewport mapping the layer was last drawn with; with no layer, it does nothing.
 *
 * A leg shorter than a pixel draws no arrow, only its label. The labels sit outside the
 * text: a line step's to the left of the earlier line's start, in the margin if need be, or
 * to the right when the viewer has no room on the left. A run gap's along label sits below the later run's
 * baseline, and its across label right of the earlier line's end when the gap goes back to
 * a new line, else above the earlier run.
 */
export function drawMeasure(svg: SVGSVGElement, geometry: BreakGeometry | null): void {
  const target = drawn.get(svg);
  if (!target || !target.layer.isConnected) return;
  target.layer.querySelector(":scope > g.measure")?.remove();
  if (!geometry) return;
  const { toViewport } = target;
  const map = ([x, y]: Point) => toViewport(x, y);
  const [from, corner, to] = [geometry.from, geometry.corner, geometry.to].map(map) as [
    Point,
    Point,
    Point,
  ];
  // The frame's directions on screen, through the same mapping as the points.
  const direction = ({ x, y }: { x: number; y: number }) => {
    const [fx, fy] = geometry.from;
    return unit(difference(from, toViewport(fx + x, fy + y)));
  };
  const advance = direction(geometry.frame.advance);
  const normal = direction(geometry.frame.normal);

  const group = element("g", { class: "measure" });
  const both: [Point, Point][] = [
    [from, corner],
    [corner, to],
  ];
  const legs = both.filter(([[x1, y1], [x2, y2]]) => Math.hypot(x2 - x1, y2 - y1) >= 1);
  // Each leg over a wider casing of the page's white, all casings first, so that the
  // arrows read over the glyphs and over the outlines they often run along.
  const lines = (name: string) =>
    legs.map(([[x1, y1], [x2, y2]]) => element("line", { class: name, x1, y1, x2, y2 }));
  group.append(
    arrowHead(),
    ...lines("casing"),
    ...lines("leg"),
    ...[from, to].map(([cx, cy]) => element("circle", { cx, cy, r: 3 })),
  );
  target.layer.append(group);

  const acrossMiddle = midpoint(from, corner);
  if (geometry.across.name === "below") {
    // Both to the left of the block: beside the across leg, and level with the along leg's
    // leftmost end, a little lower so the two never touch.
    const back = geometry.along.value < 0 ? to : corner;
    const leftmost = shift(back, normal, -LABEL_GAP);
    labelBeside(group, geometry.across, acrossMiddle, scaled(advance, -1));
    labelBeside(group, geometry.along, leftmost, scaled(advance, -1));
  } else if (geometry.along.value < 0) {
    // Back to the start of a new line: right of the earlier line's end, outside the block.
    labelBeside(group, geometry.across, acrossMiddle, advance);
    labelBeside(group, geometry.along, midpoint(corner, to), scaled(normal, -1));
  } else {
    // Within a line: above the earlier run's top, so the label covers neither run.
    const [fx, fy] = geometry.from;
    const { normal: up, size } = geometry.frame;
    const top = toViewport(fx + up.x * size, fy + up.y * size);
    labelBeside(group, geometry.across, top, normal);
    labelBeside(group, geometry.along, midpoint(corner, to), scaled(normal, -1));
  }
}

/** The arrowhead the legs end with, in livre's colour: a marker scaled with the stroke. */
function arrowHead(): SVGDefsElement {
  const defs = element("defs");
  const marker = element("marker", {
    id: "measure-arrow",
    viewBox: "0 0 10 10",
    refX: 9,
    refY: 5,
    markerWidth: 5,
    markerHeight: 5,
    orient: "auto",
  });
  marker.append(element("path", { d: "M 0 0 L 10 5 L 0 10 z" }));
  defs.append(marker);
  return defs;
}

/**
 * Label `leg` at `point`, moved `LABEL_GAP` along `side`, a unit vector on screen, and
 * anchored so that it grows away from the point. The <svg> lets labels overflow the page
 * into the margin around it; a label that would leave the area its scrolling container
 * can show, to the left or right, is flipped to the other side.
 */
function labelBeside(group: SVGGElement, leg: Leg, point: Point, side: Point): void {
  const label = element("text", { class: "label" });
  label.textContent = `${leg.name} ${formatMeasure(leg.value)}`;
  group.append(label);
  place(label, point, side);
  const box = label.getBoundingClientRect();
  const area = scrollArea(group);
  if (box.width > 0 && area && (box.left < area.left || box.right > area.right)) {
    place(label, point, scaled(side, -1));
  }
}

/**
 * The horizontal extent, in client coordinates, of everything the nearest scrolling
 * ancestor of `node` can show, scrolled or not; null when there is none.
 */
function scrollArea(node: Element): { left: number; right: number } | null {
  for (let parent = node.parentElement; parent; parent = parent.parentElement) {
    if (!/auto|scroll/.test(getComputedStyle(parent).overflowX)) continue;
    const left = parent.getBoundingClientRect().left - parent.scrollLeft;
    return { left, right: left + parent.scrollWidth };
  }
  return null;
}

function place(label: SVGTextElement, [x, y]: Point, side: Point): void {
  const [dx, dy] = side;
  const horizontal = Math.abs(dx) >= Math.abs(dy);
  label.setAttribute("x", String(x + dx * LABEL_GAP));
  label.setAttribute("y", String(y + dy * LABEL_GAP));
  label.setAttribute("text-anchor", horizontal ? (dx < 0 ? "end" : "start") : "middle");
  label.setAttribute(
    "dominant-baseline",
    horizontal ? "central" : dy > 0 ? "hanging" : "alphabetic",
  );
}

function midpoint([x1, y1]: Point, [x2, y2]: Point): Point {
  return [(x1 + x2) / 2, (y1 + y2) / 2];
}

function difference([x1, y1]: Point, [x2, y2]: Point): Point {
  return [x2 - x1, y2 - y1];
}

function scaled([x, y]: Point, factor: number): Point {
  return [x * factor, y * factor];
}

function shift([x, y]: Point, [dx, dy]: Point, by: number): Point {
  return [x + dx * by, y + dy * by];
}

/** `v` scaled to length one; zero stays zero. */
function unit([x, y]: Point): Point {
  const length = Math.hypot(x, y);
  return length > 0 ? [x / length, y / length] : [0, 0];
}
