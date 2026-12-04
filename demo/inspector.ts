// The inspector beside the page: the level switch, the page's text as livre-layout groups
// it, cut at the selected level, the run detail below it, the tabs, and the grouped hover
// and pin of runs from the text and from the overlay.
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
// index of the group below it, as `paragraphs:3`. Each group of the text (a paragraph's
// block, a line's row, a run's row) is a tab stop, so a keyboard reaches it.
//
// One target is active: the hovered one, else the focused group of the text, else the
// pinned run. Its group at the selected level is tinted on both sides, `active` on its
// outline and on its block or row, and its runs are marked, `active-run` on their markers
// and spans; the rest of livre's layer dims.

import type { Layout, Page, Run } from "./pkg/livre_wasm.js";
import { $ } from "./dom.js";
import { drawnSize } from "./run-geometry.js";
import { groupOf, groupRuns, isLevel, LEVELS, lineSegments, type Level } from "./levels.js";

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
/**
 * What the pointer or the keyboard points at: a group at the selected level, by its index
 * (the run's own at the runs level), and the runs marked within it. A guessed space marks
 * the two runs of its joint; an outline or a row with no run under the pointer, none.
 */
interface Target {
  group: number;
  runs: RunIndex[];
}

/** Where a target was pointed at: only the PDF side scrolls the text. */
type Side = "pdf" | "panel";

// The run the inspector keeps showing.
let pinned: RunIndex | null = null;
// Under the pointer, and the text's group with keyboard focus. Both name a group at the
// level they were found at, so any regrouping forgets them.
let hovered: Target | null = null;
let focused: Target | null = null;
// The text object whose hull is shown.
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
  hovered = null;
  focused = null;
  highlightedObject = null;
  showInspector();
}

/**
 * Show the text of the page on screen as grouped anew, keeping the pinned run while the
 * page has it, in its new group.
 */
export function showLayout(grouping: Layout | null): void {
  layout = grouping;
  regrouped();
}

/** Mark the active group and runs and the highlighted text object again on livre's new layer. */
export function overlayRedrawn(): void {
  markActive();
  highlightHull(highlightedObject);
}

/** Rebuild the text after a change of grouping or level, keeping only the pin. */
function regrouped(): void {
  hovered = null;
  focused = null;
  if (pinned !== null && !page?.runs[pinned]) pinned = null;
  showText();
  showRun(pinned);
  scrollToRun(pinned);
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
  // The groups are the text's top-level <div>s, between the rules.
  for (const node of nodes) if (node instanceof HTMLDivElement) node.tabIndex = 0;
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
  markActive();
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

/**
 * The active target: hovered, else focused, else the pinned run in its group. A group
 * pointed at with no run marked marks the pinned run if it holds it.
 */
function activeTarget(): Target | null {
  const pointed = hovered ?? focused;
  const pinnedGroup = pinned === null || !layout ? null : groupOf(layout, selectedLevel(), pinned);
  if (pinned === null || pinnedGroup === null) return pointed;
  // A group pointed at off any run still marks the pinned run when it holds it.
  if (pointed) {
    return pointed.runs.length === 0 && pointed.group === pinnedGroup
      ? { group: pinnedGroup, runs: [pinned] }
      : pointed;
  }
  return { group: pinnedGroup, runs: [pinned] };
}

/**
 * Tint the active group and mark its runs on the page and in the text, dimming the rest
 * of livre's layer; or clear it all when nothing is active.
 */
function markActive(): void {
  const marked = ":is(.active, .active-run, .in-group)";
  for (const element of [
    ...ui.overlay.querySelectorAll(`g.livre ${marked}`),
    ...ui.text.querySelectorAll(marked),
  ])
    element.classList.remove("active", "active-run", "in-group");
  const target = activeTarget();
  ui.overlay.classList.toggle("focus-group", target !== null);
  if (!target || !layout) return;
  const level = selectedLevel();

  const marker = (run: RunIndex) => ui.overlay.querySelector(`g.livre > .run[data-run="${run}"]`);
  for (const run of groupRuns(layout, level, target.group)) marker(run)?.classList.add("in-group");
  for (const run of target.runs) {
    marker(run)?.classList.add("active-run");
    ui.text.querySelector(`span[data-run="${run}"]`)?.classList.add("active-run");
  }
  groupOutline(level, target.group)?.classList.add("active");
  groupBlock(level, target.group)?.classList.add("active");
}

/** The outline on livre's layer of group `index` at `level`: at the runs level, its marker. */
function groupOutline(level: Level, index: number): Element | null {
  const selector = {
    runs: `.run[data-run="${index}"]`,
    lines: `.line[data-line="${index}"]`,
    paragraphs: `.paragraph[data-paragraph="${index}"]`,
  }[level];
  return ui.overlay.querySelector(`g.livre > ${selector}`);
}

/** The block or row of the text showing group `index` at `level`. */
function groupBlock(level: Level, index: number): HTMLElement | null {
  if (level === "runs") {
    return ui.text.querySelector<HTMLElement>(`span[data-run="${index}"]`)?.parentElement ?? null;
  }
  const attribute = level === "lines" ? "line" : "paragraph";
  return ui.text.querySelector<HTMLElement>(`:scope > [data-${attribute}="${index}"]`);
}

/** Scroll the text, only as much as needed, so that the row holding `run` shows. */
function scrollToRun(run: RunIndex | null): void {
  if (run === null) return;
  ui.text
    .querySelector(`span[data-run="${run}"]`)
    ?.closest("[data-line]")
    ?.scrollIntoView({ block: "nearest" });
}

/** The run the detail shows: the one `target` marks if it marks one alone, else the pinned one. */
function shownRun(target: Target | null): RunIndex | null {
  const [run, ...others] = target?.runs ?? [];
  return run !== undefined && others.length === 0 ? run : pinned;
}

/** Make `target`, pointed at from `side`, the hovered one, and show it. */
function hover(target: Target | null, side: Side): void {
  if (sameTarget(target, hovered)) return;
  hovered = target;
  showRun(shownRun(hovered));
  if (side === "pdf") scrollToRun(target?.runs[0] ?? null);
}

function sameTarget(a: Target | null, b: Target | null): boolean {
  if (a === null || b === null) return a === b;
  return a.group === b.group && a.runs.join() === b.runs.join();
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

/**
 * Pin `run`, or release the pin when `run` is already pinned or null (a click on empty
 * space), then show the hovered run, else the pinned one.
 */
function pin(run: RunIndex | null, side: Side): void {
  pinned = run === pinned ? null : run;
  showRun(shownRun(hovered));
  if (side === "pdf") scrollToRun(pinned);
}

/** The run whose marker `element` belongs to, if any. */
function markerRun(element: EventTarget | null): RunIndex | null {
  if (!(element instanceof Element)) return null;
  const marker = element.closest<SVGGElement>("g.livre .run");
  return marker ? Number(marker.dataset.run) : null;
}

/** What `element` of livre's layer points at, at the selected level: a run, or a group's outline. */
function overlayTarget(element: EventTarget | null): Target | null {
  if (!(element instanceof Element) || !layout) return null;
  const level = selectedLevel();
  const run = markerRun(element);
  if (run !== null) {
    const group = groupOf(layout, level, run);
    return group === null ? null : { group, runs: [run] };
  }
  if (level === "runs") return null;
  // Only the selected level's outlines take the pointer.
  const outline = element.closest<SVGElement>(level === "lines" ? ".line" : ".paragraph");
  const index = Number(outline?.dataset[level === "lines" ? "line" : "paragraph"]);
  return Number.isInteger(index) ? { group: index, runs: [] } : null;
}

/**
 * What `element` of the text points at, at the selected level: a run's span, a guessed
 * space (the two runs of its joint), or a group's block or row (no run).
 */
function textTarget(element: EventTarget | null): Target | null {
  if (!(element instanceof Element) || !layout) return null;
  const level = selectedLevel();
  const runOf = (node: Element | null | undefined) =>
    node instanceof HTMLElement && node.dataset.run !== undefined ? Number(node.dataset.run) : null;
  const span = element.closest("span[data-run]");
  const space = element.closest(".guessed-space");
  const runs = (
    span
      ? [runOf(span)]
      : space
        ? [runOf(space.previousElementSibling), runOf(space.nextElementSibling)]
        : []
  ).filter((run) => run !== null);
  // Off any run, the group of the first run of the block or row under the pointer.
  const block = element.closest("#text > div");
  const first = runs[0] ?? runOf(block?.querySelector("span[data-run]"));
  const group = first === null ? null : groupOf(layout, level, first);
  if (group === null) return null;
  // At the runs level a run's row is the run.
  return { group, runs: level === "runs" ? [group] : runs };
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
// Moving from one shape to the next fires `pointerout` then `pointerover`, both naming the
// next target, so the tint does not flicker.
ui.overlay.addEventListener("pointerover", (event) => hover(overlayTarget(event.target), "pdf"));
ui.overlay.addEventListener("pointerout", (event) =>
  hover(overlayTarget(event.relatedTarget), "pdf"),
);
// The <svg> ignores the pointer: a click off every marker lands on the sheet under it.
ui.overlay.parentElement?.addEventListener("click", (event) => pin(markerRun(event.target), "pdf"));

ui.text.addEventListener("pointerover", (event) => hover(textTarget(event.target), "panel"));
ui.text.addEventListener("pointerleave", () => hover(null, "panel"));
ui.text.addEventListener("click", (event) => {
  // A click that ends a selection is not a pin.
  if (!document.getSelection()?.isCollapsed) return;
  const span = event.target instanceof Element ? event.target.closest("span[data-run]") : null;
  pin(span instanceof HTMLElement ? Number(span.dataset.run) : null, "panel");
});

// A group of the text reached by the keyboard is lit as a hovered one; Enter pins its
// first run. Not on a click's focus, which would leave the group lit after the pointer.
ui.text.addEventListener("focusin", (event) => {
  const group = event.target instanceof HTMLDivElement ? event.target : null;
  focused = group?.matches(":focus-visible") ? textTarget(group) : null;
  markActive();
});
ui.text.addEventListener("focusout", () => {
  focused = null;
  markActive();
});
ui.text.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || !focused || !layout) return;
  const run = groupRuns(layout, selectedLevel(), focused.group)[0];
  if (run !== undefined) pin(run, "panel");
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && pinned !== null) pin(null, "panel");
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
    regrouped();
    for (const listener of levelListeners) listener(level);
  });
}
syncLevel();
