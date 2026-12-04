// The inspector beside the page: the level switch, the page's text as livre-layout groups
// it, cut at the selected level, the run detail below it, the tabs, and the hover and pin
// of runs from the text and from the overlay.
//
// The page tells it when the shown page changes (`showPage`), when the page's grouping
// changes (`showLayout`) and when livre's layer was drawn again (`overlayRedrawn`); it
// reads the overlay's markers by their `data-run` and `data-object`, as
// `overlay-livre.ts` writes them.
//
// The text is one `<span data-run>` per run, holding the run's text, and a
// `<span class="guessed-space" data-joint>` wherever livre-layout guessed a space, so a
// line's row reads as the line's `text`. Rows and paragraph blocks carry `data-line` and
// `data-paragraph`. A rule between two groups carries `data-break`: the level and the
// index of the group below it, as `paragraphs:3`.

import type { Layout, Page, Run } from "./pkg/livre_wasm.js";
import { $ } from "./dom.js";
import { drawnSize } from "./run-geometry.js";
import { isLevel, LEVELS, lineSegments, type Level } from "./levels.js";

/** A run by its index in `page.runs`. */
export type RunIndex = number;

const ui = {
  overlay: $("overlay", SVGSVGElement),
  tabs: [...document.querySelectorAll<HTMLButtonElement>('[role="tab"]')],
  text: $("text", HTMLDivElement),
  textCount: $("text-count", HTMLParagraphElement),
  runEmpty: $("run-empty", HTMLParagraphElement),
  runDetails: $("run-details", HTMLDivElement),
  runText: $("run-text", HTMLDivElement),
  runPinned: $("run-pinned", HTMLSpanElement),
  runFont: $("run-font", HTMLElement),
  runOrigin: $("run-origin", HTMLElement),
  runEnd: $("run-end", HTMLElement),
  runBytes: $("run-bytes", HTMLElement),
  runObject: $("run-object", HTMLButtonElement),
  runPlace: $("run-place", HTMLSpanElement),
  countRuns: $("count-runs", HTMLDivElement),
  countObjects: $("count-objects", HTMLDivElement),
  levels: [...document.querySelectorAll<HTMLInputElement>('input[name="level"]')],
};

// livre's analysis of the shown page, null when livre never reached it.
let page: Page | null = null;
// livre-layout's grouping of the shown page, null when livre never reached it.
let layout: Layout | null = null;
// The run the inspector keeps showing.
let pinned: RunIndex | null = null;
// The run under the pointer and the text object whose hull is shown.
let hoveredRun: RunIndex | null = null;
let highlightedObject: number | null = null;

/** The pinned run of the shown page, if any. */
export function pinnedRun(): RunIndex | null {
  return pinned;
}

/** The level the switch is on: paragraphs unless the visitor picked another. */
export function selectedLevel(): Level {
  const value = ui.levels.find((input) => input.checked)?.value ?? "";
  return isLevel(value) ? value : "paragraphs";
}

const levelListeners: ((level: Level) => void)[] = [];

/** Call `listener` with the new level each time the switch moves. */
export function onLevelSwitched(listener: (level: Level) => void): void {
  levelListeners.push(listener);
}

/**
 * Outline the selected level on livre's layer. A class on the <svg>, not on the group, so
 * the level survives the redraw of each render and each page change.
 */
function syncLevel(): Level {
  const level = selectedLevel();
  for (const other of LEVELS) {
    ui.overlay.classList.toggle(`level-${other}`, other === level);
  }
  return level;
}

/**
 * Show `shown`, the page now on screen, grouped as `grouping`, releasing any pinned,
 * hovered or highlighted run.
 */
export function showPage(shown: Page | null, grouping: Layout | null): void {
  page = shown;
  layout = grouping;
  pinned = null;
  hoveredRun = null;
  highlightedObject = null;
  showInspector();
}

/** Show the text of the page on screen as grouped anew, keeping the pinned run. */
export function showLayout(grouping: Layout | null): void {
  layout = grouping;
  showText();
  markActiveRun(hoveredRun ?? pinned);
}

/** Mark the active run and the highlighted text object again on livre's new markers. */
export function overlayRedrawn(): void {
  markActiveRun(hoveredRun ?? pinned);
  highlightHull(highlightedObject);
}

/** The runs of one text object, by their indices in `page.runs`. */
interface TextObjectRuns {
  /** The runs' `text_object`. */
  object: number;
  runs: RunIndex[];
}

/** The runs of `page` grouped by text object, in stream order. */
function textObjects(page: Page): TextObjectRuns[] {
  const objects: TextObjectRuns[] = [];
  page.runs.forEach((run, index) => {
    const last = objects.at(-1);
    // A text object's runs are consecutive: `text_object` never decreases along `runs`.
    if (last?.object === run.text_object) last.runs.push(index);
    else objects.push({ object: run.text_object, runs: [index] });
  });
  return objects;
}

/** Refill the inspector for the current page: counts, text, run detail. */
function showInspector(): void {
  // A dash, not 0, when livre never reached the page.
  ui.countRuns.textContent = page ? String(page.runs.length) : "–";
  ui.countObjects.textContent = page ? String(textObjects(page).length) : "–";
  showText();
  showRun(null);
}

/** "1 line", "2 lines". */
function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** Write the page's text into the panel, cut at the selected level, in drawing order. */
function showText(): void {
  const level = selectedLevel();
  if (!page || !layout) {
    ui.textCount.textContent = "–";
    ui.text.replaceChildren();
    return;
  }
  const { lines, paragraphs } = layout;
  ui.textCount.textContent =
    level === "runs"
      ? plural(page.runs.length, "run")
      : `${plural(paragraphs.length, "paragraph")}, ${plural(lines.length, "line")}`;

  const runs = page.runs;
  const nodes: HTMLElement[] = [];
  paragraphs.forEach((paragraph, paragraphIndex) => {
    if (level === "paragraphs") {
      if (paragraphIndex > 0) nodes.push(rule(level, paragraphIndex));
      const block = document.createElement("div");
      block.dataset.paragraph = String(paragraphIndex);
      block.append(...paragraph.lines.map((lineIndex) => lineRow(lineIndex, paragraphIndex, runs)));
      nodes.push(block);
      return;
    }
    for (const lineIndex of paragraph.lines) {
      if (level === "lines") {
        if (lineIndex > 0) nodes.push(rule(level, lineIndex));
        nodes.push(lineRow(lineIndex, paragraphIndex, runs));
        continue;
      }
      for (const run of lines[lineIndex]?.runs ?? []) {
        const row = groupRow(lineIndex, paragraphIndex);
        row.append(runSpan(run, runs[run]?.text ?? ""));
        nodes.push(row);
      }
    }
  });
  ui.text.replaceChildren(...nodes);
}

/** The silent rule above group `index` of `level`. Focusable, so a keyboard reaches it. */
function rule(level: Level, index: number): HTMLHRElement {
  const hr = document.createElement("hr");
  hr.tabIndex = 0;
  hr.dataset.break = `${level}:${index}`;
  return hr;
}

/** An empty row of the text, tagged with the line and paragraph it shows part of. */
function groupRow(line: number, paragraph: number): HTMLDivElement {
  const row = document.createElement("div");
  row.dataset.line = String(line);
  row.dataset.paragraph = String(paragraph);
  return row;
}

/** The row of line `index` of the layout: a span per run and per guessed space. */
function lineRow(index: number, paragraph: number, runs: readonly Run[]): HTMLDivElement {
  const row = groupRow(index, paragraph);
  const line = layout?.lines[index];
  if (!line) return row;
  row.append(
    ...lineSegments(line, runs).map((segment) => {
      if (segment.kind === "run") return runSpan(segment.run, segment.text);
      const space = document.createElement("span");
      space.className = "guessed-space";
      space.dataset.joint = String(segment.joint);
      space.title = "A space livre-layout guessed from the gap between two runs";
      space.textContent = segment.text;
      return space;
    }),
  );
  return row;
}

/** A run's text, tagged with its index. An empty run still gets its (empty) span. */
function runSpan(run: RunIndex, text: string): HTMLSpanElement {
  const span = document.createElement("span");
  span.dataset.run = String(run);
  span.textContent = text;
  return span;
}

/** Show the run at `index` in the detail, or the empty state. */
function showRun(index: RunIndex | null): void {
  const run = index === null ? undefined : page?.runs[index];
  ui.runEmpty.hidden = Boolean(run);
  ui.runDetails.hidden = !run;
  markActiveRun(run ? index : null);
  if (!run || !page || index === null) return;

  // JSON quoting shows control characters such as the NULs of 2-byte composite strings.
  ui.runText.textContent = JSON.stringify(run.text);
  ui.runPinned.hidden = index !== pinned;
  ui.runFont.textContent = run.font_kind
    ? `${run.font} · ${run.base_font ?? "(no /BaseFont)"} (${run.font_kind}) · ${sizeLabel(run)}`
    : "(none)";
  ui.runOrigin.textContent = `(${round(run.start.x)}, ${round(run.start.y)})`;
  ui.runEnd.textContent = `(${round(run.end.x)}, ${round(run.end.y)})`;
  ui.runBytes.textContent = run.bytes.match(/../g)?.join(" ") ?? "";
  const siblings = textObjects(page).find(({ object }) => object === run.text_object)?.runs ?? [];
  ui.runObject.textContent = `Object ${run.text_object + 1}`;
  ui.runObject.dataset.object = String(run.text_object);
  ui.runPlace.textContent = ` · run ${siblings.indexOf(index) + 1} of ${siblings.length}`;
}

/** Mark the run at `index` both on the page and in the text. */
function markActiveRun(index: RunIndex | null): void {
  for (const marker of ui.overlay.querySelectorAll("g.livre .run.active"))
    marker.classList.remove("active");
  for (const span of ui.text.querySelectorAll<HTMLElement>("[data-active]"))
    delete span.dataset.active;
  if (index === null) return;
  const place = `[data-run="${index}"]`;
  ui.overlay.querySelector(`g.livre .run${place}`)?.classList.add("active");
  const span = ui.text.querySelector<HTMLElement>(`span${place}`);
  if (span) span.dataset.active = "";
}

/** Highlight the hull and runs of `object` and dim the rest of livre's layer, or undo it. */
function highlightHull(object: number | null): void {
  highlightedObject = object;
  for (const shape of ui.overlay.querySelectorAll("g.livre .highlight"))
    shape.classList.remove("highlight");
  ui.overlay.classList.toggle("focus-object", object !== null);
  if (object === null) return;
  for (const shape of ui.overlay.querySelectorAll(`g.livre [data-object="${object}"]`)) {
    shape.classList.add("highlight");
  }
}

/** Pin the run at `index`, or release it if it is already pinned, and show it. */
function pinRun(index: RunIndex): void {
  pinned = index === pinned ? null : index;
  showRun(index);
}

/** The index of the run whose marker `target` belongs to, if any. */
function markerRunIndex(target: EventTarget | null): RunIndex | null {
  if (!(target instanceof Element)) return null;
  const marker = target.closest<SVGGElement>("g.livre .run");
  if (!marker) return null;
  return Number(marker.dataset.run);
}

/** The index of the run whose span `target` belongs to in the text, if any. */
function spanRunIndex(target: EventTarget | null): RunIndex | null {
  if (!(target instanceof Element)) return null;
  const span = target.closest<HTMLElement>("span[data-run]");
  if (!span) return null;
  return Number(span.dataset.run);
}

function round(value: number): number {
  return Math.round(value * 100) / 100;
}

/** The font size as drawn, then the `Tf` operand when the text matrix or the CTM scale it. */
function sizeLabel(run: Run): string {
  const drawn = round(drawnSize(run));
  const operand = round(run.size);
  return drawn === operand ? `${drawn}` : `${drawn} (Tf ${operand})`;
}

function selectTab(selected: HTMLButtonElement): void {
  for (const tab of ui.tabs) {
    const active = tab === selected;
    tab.setAttribute("aria-selected", String(active));
    tab.tabIndex = active ? 0 : -1;
    $(tab.getAttribute("aria-controls") ?? "", HTMLElement).hidden = !active;
  }
}

// The markers live in the <svg>, rebuilt on each render: listen on the <svg> itself.
ui.overlay.addEventListener("pointerover", (event) => {
  const index = markerRunIndex(event.target);
  if (index === null) return;
  hoveredRun = index;
  showRun(index);
});
ui.overlay.addEventListener("pointerout", (event) => {
  // Moving between the parts of one marker is not leaving it.
  if (
    markerRunIndex(event.target) === null ||
    markerRunIndex(event.relatedTarget ?? document.body) !== null
  )
    return;
  hoveredRun = null;
  showRun(pinned);
});
ui.overlay.addEventListener("click", (event) => {
  const index = markerRunIndex(event.target);
  if (index !== null) pinRun(index);
});

ui.text.addEventListener("pointerover", (event) => {
  hoveredRun = spanRunIndex(event.target);
  showRun(hoveredRun ?? pinned);
});
ui.text.addEventListener("pointerleave", () => {
  hoveredRun = null;
  showRun(pinned);
});
ui.text.addEventListener("click", (event) => {
  // A click that ends a selection is not a pin.
  if (!document.getSelection()?.isCollapsed) return;
  const index = spanRunIndex(event.target);
  if (index !== null) pinRun(index);
});

// The run's text object: hovered or focused, its hull shows on the page.
const showObject = () => highlightHull(Number(ui.runObject.dataset.object));
const hideObject = () => highlightHull(null);
ui.runObject.addEventListener("pointerenter", showObject);
ui.runObject.addEventListener("focus", showObject);
ui.runObject.addEventListener("pointerleave", hideObject);
ui.runObject.addEventListener("blur", hideObject);

for (const tab of ui.tabs) tab.addEventListener("click", () => selectTab(tab));
// Arrow keys move between tabs, as the WAI-ARIA tabs pattern expects.
ui.tabs[0]?.parentElement?.addEventListener("keydown", (event) => {
  const step = ({ ArrowRight: 1, ArrowLeft: -1 } as Record<string, number>)[event.key];
  if (!step) return;
  const current = ui.tabs.findIndex((tab) => tab === document.activeElement);
  const next = ui.tabs[(current + step + ui.tabs.length) % ui.tabs.length];
  if (!next) return;
  selectTab(next);
  next.focus();
});

for (const input of ui.levels) {
  input.addEventListener("change", () => {
    const level = syncLevel();
    showText();
    markActiveRun(hoveredRun ?? pinned);
    for (const listener of levelListeners) listener(level);
  });
}
syncLevel();
