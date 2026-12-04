// livre's layer: what livre extracted, drawn over the pdf.js render.
//
// livre knows where each shown string starts and ends, from the font widths, and the font
// size as drawn. So each run is a box from its start to its end, one font size tall, with a
// dot at its baseline origin and a tick at each character's start, to compare glyph by
// glyph with the pdf.js render. Each text object also gets a hull around its runs' boxes,
// shown only while the inspector highlights it: Word exports split a line into many small
// text objects, whose hulls would otherwise cover the page in overlapping frames.
// `run-geometry.ts` shapes the boxes and ticks.

import type { Page } from "./pkg/livre_wasm.js";
import type { PageViewport } from "./pdfjs.js";
import { type Corners, type Point, runCorners, runTicks } from "./run-geometry.js";
import { element } from "./svg.js";

/**
 * Replace the `<g class="livre">` in `svg` with livre's markers for `page`.
 *
 * `page` may be partial when it has an error. `viewport` is the pdf.js `PageViewport`
 * the page was rendered with; points go through `convertToViewportPoint`, so rotation,
 * crop box and scale apply to both overlays alike. A page with no runs yields an empty
 * group.
 *
 * Each run's group carries `data-run`, its index in `page.runs`, and `data-object`, its
 * `text_object`; each hull carries `data-object`.
 * The page reads them to show a run in its inspector and to highlight a hull.
 */
export function drawLivreLayer(
  svg: SVGSVGElement,
  page: Page,
  viewport: PageViewport,
): SVGGElement {
  svg.querySelector(":scope > g.livre")?.remove();
  const layer = element("g", { class: "livre" });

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
    layer.append(runMarker(viewportCorners, origin, ticks, run.text_object, runIndex));
  });
  // Behind the markers, so they never take their pointer events.
  layer.prepend(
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

  svg.append(layer);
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
