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
// Behind the runs, the layer outlines `livre-layout`'s lines and paragraphs, shaped by
// `levels.ts`. All are drawn whatever the level: a `level-*` class on the <svg> picks
// which show, so switching level draws nothing.

import type { Layout, Page } from "./pkg/livre_wasm.js";
import type { PageViewport } from "./pdfjs.js";
import { layoutShapes, runPlaces, type RunPlace } from "./levels.js";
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
      marker.dataset.paragraph = String(place.paragraph);
    }
    layer.append(marker);
  });
  // Behind the markers, so they never take their pointer events; paragraphs behind lines.
  const outlines = layout ? layoutShapes(layout, toViewport) : { lines: [], paragraphs: [] };
  layer.prepend(
    ...outlines.paragraphs.map(({ x, y, width, height }, index) =>
      element("rect", { class: "paragraph", x, y, width, height, "data-paragraph": index }),
    ),
    ...outlines.lines.map((corners, index) =>
      element("polygon", {
        class: "line",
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
  );

  // In place of the previous layer, so a regrouped page keeps its order with pdf.js's.
  if (previous) previous.replaceWith(layer);
  else svg.append(layer);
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
