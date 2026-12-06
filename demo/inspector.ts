// The inspector beside the page: the level switch, the page's text as livre-layout groups
// it, cut at the selected level, the detail dock below it, and the grouped hover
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
//
// A rule is silent at rest. At the paragraphs level it is a paragraph's `before`; at the
// lines level, a joint of the paragraph between its two lines (a join), or the `before`
// of the paragraph below (a break, drawn heavier). The runs level has none: the run's
// detail shows the gap before it. A rule, a guessed space, or the gap on the page between
// two groups at the selected level is a boundary target too: hovered, focused or
// pinned, it lights the groups on either side, shows its label on the rule, its measure
// table in the detail, and on the PDF the offset it measured (`drawMeasure`). The tally
// above the text counts the breaks by failed condition; an entry hovered or focused
// marks, `marked`, what it counts.
// A button over the text's corner copies the page's text in the selected level's format
// (`levelText`).
//
// The detail is a dock of fixed height under the text, so a hover never resizes the text:
// a header naming what it shows, with a button copying the pinned group, over a body that
// scrolls a long table.

import type { Layout, Page, Run, Thresholds } from "./pkg/livre_wasm.js";
import { boundaryGeometry, type BreakGeometry } from "./break-geometry.js";
import { $ } from "./dom.js";
import { drawMeasure } from "./overlay-livre.js";
import { drawnSize } from "./run-geometry.js";
import {
  boundaryBefore,
  boundaryLabel,
  boundaryRows,
  breakTally,
  formatMeasure,
  groupOf,
  DEFAULT_LEVEL,
  groupRuns,
  isLevel,
  LEVELS,
  levelText,
  lineParagraphs,
  lineSegments,
  previousInParagraphs,
  TALLY_NAMES,
  type BoundaryView,
  type Level,
  type MeasureRow,
  type TallyEntry,
  type TallyKey,
} from "./levels.js";

/** A run by its index in `page.runs`. */
export type RunIndex = number;

const ui = {
  overlay: $("overlay", SVGSVGElement),
  text: $("text", HTMLDivElement),
  textCount: $("text-count", HTMLParagraphElement),
  textCopy: $("text-copy", HTMLButtonElement),
  textCopyLabel: $("text-copy-label", HTMLSpanElement),
  dockTitle: $("dock-title", HTMLParagraphElement),
  dockPinned: $("dock-pinned", HTMLSpanElement),
  dockCopy: $("dock-copy", HTMLButtonElement),
  dockCopyLabel: $("dock-copy-label", HTMLSpanElement),
  runDetails: $("run-details", HTMLDivElement),
  runText: $("run-text", HTMLDivElement),
  runFont: $("run-font", HTMLElement),
  runOrigin: $("run-origin", HTMLElement),
  runEnd: $("run-end", HTMLElement),
  runBytes: $("run-bytes", HTMLElement),
  runObject: $("run-object", HTMLButtonElement),
  runPlace: $("run-place", HTMLSpanElement),
  runBefore: $("run-before", HTMLDivElement),
  runBeforeTitle: $("run-before-title", HTMLSpanElement),
  runBeforeLabel: $("run-before-label", HTMLSpanElement),
  runBeforeTable: $("run-before-table", HTMLTableElement),
  tally: $("break-tally", HTMLParagraphElement),
  boundaryDetails: $("boundary-details", HTMLDivElement),
  boundaryLabel: $("boundary-label", HTMLParagraphElement),
  boundaryTable: $("boundary-table", HTMLTableElement),
  boundaryNote: $("boundary-note", HTMLParagraphElement),
  countRuns: $("count-runs", HTMLSpanElement),
  countObjects: $("count-objects", HTMLSpanElement),
  levels: [...document.querySelectorAll<HTMLInputElement>('input[name="level"]')],
  // The tab row's short form of the switch, below 1024px, kept in step with the strip's.
  levelsCompact: [...document.querySelectorAll<HTMLInputElement>('input[name="level-compact"]')],
  moreCopy: $("more-copy", HTMLButtonElement),
  moreCopyLabel: $("more-copy-label", HTMLSpanElement),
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
// What the page is grouped under, for the measure tables.
let thresholds: Thresholds | null = null;

/**
 * A boundary: the one before `run` at `level`, as `boundaryBefore` finds it. Named by the
 * run below rather than by a group's index, so a pin survives a regroup that keeps it.
 * At the runs level, a joint or a line's `before`, whatever level the text is cut at.
 */
interface BoundaryRef {
  level: Level;
  run: RunIndex;
}

// The pinned boundary, never at once with a pinned run; the one under the pointer; and
// the rule with keyboard focus. Hover and focus are forgotten by any regrouping.
let pinnedBoundary: BoundaryRef | null = null;
let hoveredBoundary: BoundaryRef | null = null;
let focusedBoundary: BoundaryRef | null = null;
// The tally's entries for the text shown, and the one hovered or focused.
let tally: TallyEntry[] = [];
let markedKey: TallyKey | null = null;

/** The pinned run of the shown page, if any. */
export function pinnedRun(): RunIndex | null {
  return pinned;
}

/** The level the switch is on: paragraphs unless the visitor picked another. */
export function selectedLevel(): Level {
  const value = ui.levels.find((input) => input.checked)?.value ?? "";
  return isLevel(value) ? value : DEFAULT_LEVEL;
}

const levelListeners: ((level: Level) => void)[] = [];

/** Call `listener` with the new level each time the switch moves. */
export function onLevelSwitched(listener: (level: Level) => void): void {
  levelListeners.push(listener);
}

/**
 * Move the switch to `level` as a visitor's pick would, both forms of it, telling the
 * `onLevelSwitched` listeners; nothing when it is there already. Focus stays where it is.
 */
export function setLevel(level: Level): void {
  const input = ui.levels.find((candidate) => candidate.value === level);
  if (input === undefined || input.checked) return;
  input.checked = true;
  input.dispatchEvent(new Event("change"));
}

/**
 * Outline the selected level on livre's layer. A class on the <svg>, not on the group, so
 * the level survives the redraw of each render and each page change.
 */
function syncLevel(): Level {
  const level = selectedLevel();
  for (const input of ui.levelsCompact) input.checked = input.value === level;
  for (const other of LEVELS) {
    ui.overlay.classList.toggle(`level-${other}`, other === level);
  }
  return level;
}

/**
 * Show `shown`, the page now on screen, grouped as `grouping` under `under`, releasing
 * any pinned, hovered or highlighted run or boundary.
 */
export function showPage(shown: Page | null, grouping: Layout | null, under: Thresholds): void {
  page = shown;
  layout = grouping;
  thresholds = under;
  pinned = null;
  pinnedBoundary = null;
  hovered = null;
  focused = null;
  highlightedObject = null;
  showInspector();
}

/**
 * Show the text of the page on screen as grouped anew under `under`, keeping the pinned
 * run while the page has it, in its new group, and the pinned boundary while it is one.
 */
export function showLayout(grouping: Layout | null, under: Thresholds): void {
  layout = grouping;
  thresholds = under;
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
  hoveredBoundary = null;
  focusedBoundary = null;
  markedKey = null;
  if (pinned !== null && !page?.runs[pinned]) pinned = null;
  if (pinnedBoundary && !resolve(pinnedBoundary)) pinnedBoundary = null;
  showText();
  showDetail();
  scrollToRun(pinned ?? pinnedBoundary?.run ?? null);
}

/**
 * The boundary `ref` names in the current layout, if it is still one there and shows at
 * the selected level: a joint everywhere, a rule only at its own level.
 */
function resolve(ref: BoundaryRef): BoundaryView | null {
  if (!layout || (ref.level !== "runs" && ref.level !== selectedLevel())) return null;
  const view = boundaryBefore(layout, ref.level, ref.run);
  return view?.groups ? view : null;
}

function sameRef(a: BoundaryRef | null, b: BoundaryRef | null): boolean {
  if (a === null || b === null) return a === b;
  return a.level === b.level && a.run === b.run;
}

/** The boundary a rule of the text stands for. */
function ruleRef(rule: HTMLHRElement): BoundaryRef | null {
  const [level = "", index] = (rule.dataset.break ?? "").split(":");
  const run = layout && isLevel(level) ? groupRuns(layout, level, Number(index))[0] : undefined;
  return run === undefined || !isLevel(level) ? null : { level, run };
}

/** The rule of the text standing for `ref`, if the text shows one. */
function ruleOf(ref: BoundaryRef | null): HTMLHRElement | null {
  if (!ref || !layout || ref.level === "runs") return null;
  const index = groupOf(layout, ref.level, ref.run);
  return ui.text.querySelector<HTMLHRElement>(`hr[data-break="${ref.level}:${index}"]`);
}

/** The gap target on livre's layer standing for `ref`, if the page shows one. */
function gapOf(ref: BoundaryRef | null): SVGElement | null {
  if (!ref) return null;
  return ui.overlay.querySelector<SVGElement>(
    `g.livre > .gap[data-boundary="${ref.level}:${ref.run}"]`,
  );
}

/**
 * The boundary the gap target `element` lies in stands for, if it is one at the selected
 * level: only those take the pointer.
 */
function gapRef(element: EventTarget | null): BoundaryRef | null {
  if (!(element instanceof Element)) return null;
  const gap = element.closest<SVGElement>("g.livre > .gap[data-boundary]");
  const [level = "", run] = (gap?.dataset.boundary ?? "").split(":");
  if (!isLevel(level) || level !== selectedLevel()) return null;
  const ref = { level, run: Number(run) };
  return Number.isInteger(ref.run) && resolve(ref) ? ref : null;
}

/** The rule `element` lies in, if any. */
function ruleAt(element: EventTarget | null): HTMLHRElement | null {
  return element instanceof Element ? element.closest<HTMLHRElement>("hr[data-break]") : null;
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
  showDetail();
}

/** "1 line", "2 lines". */
function plural(count: number, noun: string): string {
  return `${count} ${noun}${count === 1 ? "" : "s"}`;
}

/** Write the page's text into the panel, cut at the selected level, in drawing order. */
function showText(): void {
  const level = selectedLevel();
  showTally(level);
  ui.textCopy.disabled = !page || !layout;
  if (!page || !layout) {
    ui.textCount.textContent = "–";
    ui.text.replaceChildren();
    return;
  }
  const { lines, paragraphs } = layout;
  const blank = lines.filter((line) => line.blank).length;
  ui.textCount.textContent =
    level === "runs"
      ? plural(page.runs.length, "run")
      : `${plural(paragraphs.length, "paragraph")}, ${plural(lines.length - blank, "line")}` +
        (blank > 0 ? ` (${blank} blank)` : "");

  const runs = page.runs;
  const nodes: HTMLElement[] = [];
  if (level === "paragraphs") {
    // Blank lines are in no paragraph: this level leaves them out.
    paragraphs.forEach((paragraph, paragraphIndex) => {
      if (paragraphIndex > 0) nodes.push(rule(level, paragraphIndex));
      const block = document.createElement("div");
      block.dataset.paragraph = String(paragraphIndex);
      block.append(...paragraph.lines.map((lineIndex) => lineRow(lineIndex, paragraphIndex, runs)));
      nodes.push(block);
    });
  } else {
    // Every line in drawing order. A blank line, in no paragraph and skipped by the
    // paragraph rule, is left out of the lines level, outlined on the PDF only: a page can
    // draw dozens. Its runs stay at the runs level, marked.
    const lineParagraph = lineParagraphs(layout);
    lines.forEach((line, lineIndex) => {
      const paragraphIndex = lineParagraph[lineIndex] ?? null;
      if (level === "lines") {
        if (line.blank) return;
        if (previousInParagraphs(layout!, lineIndex) !== null) nodes.push(rule(level, lineIndex));
        nodes.push(lineRow(lineIndex, paragraphIndex, runs));
        return;
      }
      for (const run of line.runs) {
        const row = groupRow(lineIndex, paragraphIndex);
        row.append(runSpan(run, runs[run]?.text ?? ""));
        nodes.push(row);
      }
    });
  }
  // The groups are the text's top-level <div>s, between the rules.
  for (const node of nodes) if (node instanceof HTMLDivElement) node.tabIndex = 0;
  ui.text.replaceChildren(...nodes);
}

/**
 * The silent rule above group `index` of `level`, carrying its label for when it is
 * active. Focusable, so a keyboard reaches it. A break at the lines level, between two
 * paragraphs, is drawn heavier than the joins between the lines of one.
 */
function rule(level: Level, index: number): HTMLHRElement {
  const hr = document.createElement("hr");
  hr.tabIndex = 0;
  hr.dataset.break = `${level}:${index}`;
  const ref = ruleRef(hr);
  const view = ref && layout ? boundaryBefore(layout, ref.level, ref.run) : null;
  if (view && thresholds) {
    const label = boundaryLabel(view.boundary, thresholds);
    hr.dataset.label = label;
    hr.setAttribute("aria-label", `${view.broken ? "Break" : "Join"}: ${label}`);
    hr.classList.toggle("heavy", level === "lines" && view.broken);
  }
  return hr;
}

/** "breaks: below 9 size 3", an entry per failed condition, each a tab stop. */
function showTally(level: Level): void {
  tally = layout ? breakTally(layout, level) : [];
  if (!layout) {
    ui.tally.replaceChildren();
    return;
  }
  const lead = document.createElement("span");
  lead.textContent =
    tally.length === 0 ? "no breaks" : level === "runs" ? "line breaks:" : "breaks:";
  ui.tally.replaceChildren(
    lead,
    ...tally.map(({ key, breaks }) => {
      const entry = document.createElement("button");
      entry.type = "button";
      entry.className = "tally-entry";
      entry.dataset.key = key;
      entry.append(TALLY_NAMES[key], " ");
      const count = document.createElement("span");
      count.className = "font-semibold text-zinc-950 dark:text-white";
      count.textContent = String(breaks.length);
      entry.append(count);
      return entry;
    }),
  );
}

/** Mark what the hovered or focused tally entry counts: rules, or at the runs level rows. */
function markTally(): void {
  for (const element of ui.text.querySelectorAll(".marked")) element.classList.remove("marked");
  for (const entry of ui.tally.querySelectorAll<HTMLElement>(".tally-entry")) {
    entry.classList.toggle("marked", entry.dataset.key === markedKey);
  }
  const entry = tally.find(({ key }) => key === markedKey);
  if (!entry || !layout) return;
  const level = selectedLevel();
  for (const index of entry.breaks) {
    const counted =
      level === "runs"
        ? groupBlock("runs", layout.lines[index]?.runs[0] ?? -1)
        : level === "lines"
          ? ui.text.querySelector(`hr[data-break="lines:${layout.paragraphs[index]?.lines[0]}"]`)
          : ui.text.querySelector(`hr[data-break="paragraphs:${index}"]`);
    counted?.classList.add("marked");
  }
}

/**
 * An empty row of the text, tagged with the line and paragraph it shows part of; a line in
 * no paragraph, being blank, is marked `blank` instead.
 */
function groupRow(line: number, paragraph: number | null): HTMLDivElement {
  const row = document.createElement("div");
  row.dataset.line = String(line);
  if (paragraph === null) row.classList.add("blank");
  else row.dataset.paragraph = String(paragraph);
  return row;
}

/** The row of line `index` of the layout: a span per run and per guessed space. */
function lineRow(index: number, paragraph: number | null, runs: readonly Run[]): HTMLDivElement {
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

/**
 * The dock's header when it shows nothing. A screen that cannot hover, a phone, is
 * told to tap, since a tap is what shows and pins there.
 */
function dockHint(): string {
  return matchMedia("(hover: none)").matches
    ? "Tap a run, a rule or a gap to pin it"
    : "Hover or focus a run, a rule or a gap · click to pin";
}

/**
 * Fill the dock: the active boundary's table if one is active, else the run the hover
 * marks alone, else the pinned run, else the hint; its header; and mark what is active.
 * The dock's box has a fixed height: nothing here changes its size.
 */
function showDetail(): void {
  const ref = activeBoundary();
  const view = ref && resolve(ref);
  ui.boundaryDetails.hidden = !view;
  if (ref && view) {
    showRun(null);
    showBoundary(ref, view);
    showHeader(boundaryTitle(ref, view), sameRef(ref, pinnedBoundary));
  } else {
    const run = shownRun(hovered);
    const shown = showRun(run);
    showHeader(shown && run !== null ? `Run ${run + 1}` : null, shown && run === pinned);
  }
  ui.dockCopy.classList.toggle("invisible", pinnedText() === null);
  markActive();
}

/** Title the dock `title`, marked pinned if `isPinned`, or show the hint when null. */
function showHeader(title: string | null, isPinned: boolean): void {
  ui.dockTitle.textContent = title ?? dockHint();
  ui.dockTitle.toggleAttribute("data-shown", title !== null);
  ui.dockPinned.hidden = title === null || !isPinned;
}

/**
 * The pinned group's text in the selected level's format (`levelText`): a pinned run's
 * group at the selected level, or the group a pinned boundary starts, at the boundary's
 * own level (the run after a guessed space). Null when nothing is pinned.
 */
function pinnedText(): string | null {
  if (!page || !layout) return null;
  const [level, run] = pinnedBoundary
    ? [pinnedBoundary.level, pinnedBoundary.run]
    : [selectedLevel(), pinned];
  const group = run === null ? null : groupOf(layout, level, run);
  return group === null ? null : levelText(layout, page.runs, level, group);
}

/** The singular noun of the groups a boundary at `level` lies between. */
const GROUP_NOUNS: Record<Level, string> = {
  runs: "run",
  lines: "line",
  paragraphs: "paragraph",
};

/** "Break before paragraph 3", 1-based as a reader counts. */
function boundaryTitle(ref: BoundaryRef, view: BoundaryView): string {
  const below = view.groups?.[1];
  if (below === undefined) return `The first of the page`;
  const kind = view.broken ? "Break" : "Join";
  return `${kind} before ${GROUP_NOUNS[ref.level]} ${below + 1}`;
}

/** What the boundary's label reads, with what was measured when it says nothing more. */
function boundaryNote({ boundary, space }: BoundaryView): string {
  if (boundary.kind === "unmeasurable") {
    return "One side has no drawn size or no direction: the break is forced, nothing was measured.";
  }
  if (boundary.kind === "measured" && "below" in boundary) {
    // A step is measured from the last line with text: say so when it skipped blank lines.
    const step =
      "Measured from the line above's start to the next one's, in sizes of the line above.";
    return boundary.blank > 0
      ? `${step} Skipped in between: ${plural(boundary.blank, "blank line")}.`
      : step;
  }
  const measure =
    "Measured from the line's end so far to the next run's start, in sizes of its last run.";
  return space === null
    ? measure
    : `${measure} ${space ? "A space was guessed here." : "No space was added."}`;
}

/** Show `ref`, resolved as `view`, in the detail: its title, label, table and note. */
function showBoundary(ref: BoundaryRef, view: BoundaryView): void {
  ui.boundaryLabel.textContent = thresholds ? boundaryLabel(view.boundary, thresholds) : "";
  fillTable(ui.boundaryTable, thresholds ? boundaryRows(view.boundary, thresholds) : []);
  ui.boundaryNote.textContent = boundaryNote(view);
}

/** "yes" or a measure, as a table cell shows a value. */
function cellValue(value: number | boolean): string {
  return typeof value === "boolean" ? (value ? "yes" : "no") : formatMeasure(value);
}

/** "over by 0.30" on a fail, "0.70 to spare" on a pass, nothing for `parallel`. */
function marginText({ margin, comparison, failed }: MeasureRow): string {
  if (margin === null) return "";
  const amount = formatMeasure(margin);
  if (!failed) return `${amount} to spare`;
  return comparison === "≤" ? `over by ${amount}` : `short by ${amount}`;
}

/** Fill `table` with a row per measure: name, value, requirement, verdict, margin. */
function fillTable(table: HTMLTableElement, rows: MeasureRow[]): void {
  table.hidden = rows.length === 0;
  const body = document.createElement("tbody");
  for (const row of rows) {
    const tr = document.createElement("tr");
    tr.classList.toggle("failed", row.failed);
    const requirement =
      row.comparison === null || row.threshold === null
        ? "yes"
        : `${row.comparison} ${formatMeasure(row.threshold)}`;
    for (const text of [
      row.name,
      cellValue(row.value),
      requirement,
      row.failed ? "fail" : "ok",
      marginText(row),
    ]) {
      const td = document.createElement("td");
      td.textContent = text;
      tr.append(td);
    }
    body.append(tr);
  }
  table.replaceChildren(body);
}

/** At the runs level, the gap before `run` under the run's detail; hidden elsewhere. */
function showRunBefore(run: RunIndex): void {
  const view = selectedLevel() === "runs" && layout ? boundaryBefore(layout, "runs", run) : null;
  ui.runBefore.hidden = !view || !thresholds;
  if (!view || !thresholds) return;
  const kind =
    view.boundary.kind === "first"
      ? "First of the page"
      : view.broken
        ? "Line break before it:"
        : `Joint before it, ${view.space ? "space guessed" : "no space"}:`;
  ui.runBeforeTitle.textContent = kind;
  ui.runBeforeLabel.textContent = boundaryLabel(view.boundary, thresholds);
  fillTable(ui.runBeforeTable, boundaryRows(view.boundary, thresholds));
}

/** Show the run at `index` in the dock's body, or hide it; whether a run is shown. */
function showRun(index: RunIndex | null): boolean {
  const run = index === null ? undefined : page?.runs[index];
  ui.runDetails.hidden = !run;
  if (!run || !page || index === null) return false;
  showRunBefore(index);

  // JSON quoting shows control characters such as the NULs of 2-byte composite strings.
  ui.runText.textContent = JSON.stringify(run.text);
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
  return true;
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
 * The active boundary: hovered, else focused, else pinned. A hovered or focused group
 * outranks a focused or pinned boundary, as it would a pinned run.
 */
function activeBoundary(): BoundaryRef | null {
  if (hoveredBoundary) return hoveredBoundary;
  if (hovered) return null;
  if (focusedBoundary) return focusedBoundary;
  if (focused) return null;
  return pinnedBoundary;
}

/** What is lit: the groups tinted and the runs marked within them, at the selected level. */
interface Lit {
  groups: number[];
  runs: RunIndex[];
}

/**
 * What the active target or boundary lights. A rule lights the groups either side of it;
 * a joint, the group holding its two runs, with both marked.
 */
function lit(): Lit | null {
  const ref = activeBoundary();
  if (ref) {
    const view = resolve(ref);
    const grouping = layout;
    if (!view?.groups || !grouping) return null;
    if (ref.level !== "runs") return { groups: view.groups, runs: [] };
    const level = selectedLevel();
    const groups = view.groups.flatMap((run) => groupOf(grouping, level, run) ?? []);
    return { groups: [...new Set(groups)], runs: view.groups };
  }
  const target = activeTarget();
  return target && { groups: [target.group], runs: target.runs };
}

/**
 * Tint the active groups and mark their runs on the page and in the text, dimming the
 * rest of livre's layer, and show the active rule's label; or clear it all when nothing
 * is active.
 */
function markActive(): void {
  const marked = ":is(.active, .active-run, .in-group)";
  for (const element of [
    ...ui.overlay.querySelectorAll(`g.livre ${marked}`),
    ...ui.text.querySelectorAll(marked),
  ])
    element.classList.remove("active", "active-run", "in-group");
  ruleOf(activeBoundary())?.classList.add("active");
  gapOf(activeBoundary())?.classList.add("active");
  drawMeasure(ui.overlay, activeGeometry());
  const shown = lit();
  ui.overlay.classList.toggle("focus-group", shown !== null);
  if (!shown || !layout) return;
  const level = selectedLevel();

  const marker = (run: RunIndex) => ui.overlay.querySelector(`g.livre > .run[data-run="${run}"]`);
  for (const group of shown.groups) {
    for (const run of groupRuns(layout, level, group)) marker(run)?.classList.add("in-group");
    groupOutline(level, group)?.classList.add("active");
    groupBlock(level, group)?.classList.add("active");
  }
  for (const run of shown.runs) {
    marker(run)?.classList.add("active-run");
    ui.text.querySelector(`span[data-run="${run}"]`)?.classList.add("active-run");
  }
}

/** What the active boundary measured, to draw on the PDF; null when it measured nothing. */
function activeGeometry(): BreakGeometry | null {
  const ref = activeBoundary();
  if (!ref || !layout || !page || !resolve(ref)) return null;
  return boundaryGeometry(layout, page.runs, ref.level, ref.run);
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

/**
 * Make `target`, pointed at from `side`, the hovered one, or with no target `boundary`,
 * a rule under the pointer; and show it.
 */
function hover(target: Target | null, side: Side, boundary: BoundaryRef | null = null): void {
  if (sameTarget(target, hovered) && sameRef(boundary, hoveredBoundary)) return;
  hovered = target;
  hoveredBoundary = boundary;
  showDetail();
  if (side === "pdf") scrollToRun(target?.runs[0] ?? boundary?.run ?? null);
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
 * space), then show the hovered run, else the pinned one. A pinned boundary is released.
 */
function pin(run: RunIndex | null, side: Side): void {
  pinned = run === pinned ? null : run;
  pinnedBoundary = null;
  showDetail();
  if (side === "pdf") scrollToRun(pinned);
}

/** Pin the boundary `ref`, releasing any pinned run, or release it when already pinned. */
function pinBoundary(ref: BoundaryRef): void {
  pinnedBoundary = sameRef(ref, pinnedBoundary) ? null : ref;
  pinned = null;
  showDetail();
}

/** The joint a guessed space stands for: the run gap before the run after it. */
function spaceRef(space: Element): BoundaryRef | null {
  const next = space.nextElementSibling;
  return next instanceof HTMLElement && next.dataset.run !== undefined
    ? { level: "runs", run: Number(next.dataset.run) }
    : null;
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

// The markers live in the <svg>, rebuilt on each render: listen on the <svg> itself.
// Moving from one shape to the next fires `pointerout` then `pointerover`, both naming the
// next target, so the tint does not flicker. A gap between two groups stands for their
// boundary, as a rule of the text does.
const hoverOverlay = (element: EventTarget | null) => {
  const gap = gapRef(element);
  if (gap) hover(null, "pdf", gap);
  else hover(overlayTarget(element), "pdf");
};
ui.overlay.addEventListener("pointerover", (event) => hoverOverlay(event.target));
ui.overlay.addEventListener("pointerout", (event) => hoverOverlay(event.relatedTarget));
// The <svg> ignores the pointer: a click off every marker lands on the sheet under it.
ui.overlay.parentElement?.addEventListener("click", (event) => {
  const gap = gapRef(event.target);
  if (gap) pinBoundary(gap);
  else pin(markerRun(event.target), "pdf");
});

ui.text.addEventListener("pointerover", (event) => {
  const rule = ruleAt(event.target);
  if (rule) hover(null, "panel", ruleRef(rule));
  else hover(textTarget(event.target), "panel");
});
ui.text.addEventListener("pointerleave", () => hover(null, "panel"));
ui.text.addEventListener("click", (event) => {
  // A click that ends a selection is not a pin.
  if (!document.getSelection()?.isCollapsed) return;
  const element = event.target instanceof Element ? event.target : null;
  const rule = ruleAt(element);
  const space = element?.closest(".guessed-space");
  const ref = rule ? ruleRef(rule) : space ? spaceRef(space) : null;
  if (ref) {
    pinBoundary(ref);
    return;
  }
  const span = element?.closest("span[data-run]");
  pin(span instanceof HTMLElement ? Number(span.dataset.run) : null, "panel");
});

// A group or a rule of the text reached by the keyboard is lit as a hovered one; Enter
// pins a group's first run, or the rule. Not on a click's focus, which would leave it lit
// after the pointer.
ui.text.addEventListener("focusin", (event) => {
  const visible = event.target instanceof Element && event.target.matches(":focus-visible");
  const group = visible && event.target instanceof HTMLDivElement ? event.target : null;
  const rule = visible && event.target instanceof HTMLHRElement ? event.target : null;
  focused = group ? textTarget(group) : null;
  focusedBoundary = rule ? ruleRef(rule) : null;
  showDetail();
});
ui.text.addEventListener("focusout", () => {
  focused = null;
  focusedBoundary = null;
  showDetail();
});
ui.text.addEventListener("keydown", (event) => {
  if (event.key !== "Enter" || !layout) return;
  if (focusedBoundary) {
    pinBoundary(focusedBoundary);
    return;
  }
  const run = focused ? groupRuns(layout, selectedLevel(), focused.group)[0] : undefined;
  if (run !== undefined) pin(run, "panel");
});
document.addEventListener("keydown", (event) => {
  if (event.key === "Escape" && (pinned !== null || pinnedBoundary !== null)) pin(null, "panel");
});

// A tally entry hovered or focused marks the rules it counts.
const markKey = (key: TallyKey | null) => {
  if (key === markedKey) return;
  markedKey = key;
  markTally();
};
const entryKey = (element: EventTarget | null) => {
  const entry = element instanceof Element ? element.closest<HTMLElement>(".tally-entry") : null;
  return tally.find(({ key }) => key === entry?.dataset.key)?.key ?? null;
};
ui.tally.addEventListener("pointerover", (event) => markKey(entryKey(event.target)));
ui.tally.addEventListener("pointerleave", () => markKey(null));
ui.tally.addEventListener("focusin", (event) => markKey(entryKey(event.target)));
ui.tally.addEventListener("focusout", (event) => markKey(entryKey(event.relatedTarget)));

// The run's text object: hovered or focused, its hull shows on the page.
const showObject = () => highlightHull(Number(ui.runObject.dataset.object));
const hideObject = () => highlightHull(null);
ui.runObject.addEventListener("pointerenter", showObject);
ui.runObject.addEventListener("focus", showObject);
ui.runObject.addEventListener("pointerleave", hideObject);
ui.runObject.addEventListener("blur", hideObject);

/**
 * A copy button's click: copy what `text` returns, if anything, then say "Copied" or
 * "Failed" in `label` for a moment before it reads `rest` again. The button's width is
 * fixed by hidden labels beside the shown one.
 */
function copier(label: HTMLElement, rest: string, text: () => string | null): () => void {
  let timer: ReturnType<typeof setTimeout> | undefined;
  return async () => {
    const copied = text();
    if (copied === null) return;
    let outcome = "Copied";
    try {
      await navigator.clipboard.writeText(copied);
    } catch {
      outcome = "Failed";
    }
    clearTimeout(timer);
    label.textContent = outcome;
    timer = setTimeout(() => {
      label.textContent = rest;
    }, 1500);
  };
}

// One source for both page-text buttons, so the "⋯" menu below 1024px copies exactly what
// the text's corner does.
const pageText = () => (page && layout ? levelText(layout, page.runs, selectedLevel()) : null);
ui.textCopy.addEventListener("click", copier(ui.textCopyLabel, "Copy", pageText));
ui.moreCopy.addEventListener("click", copier(ui.moreCopyLabel, "Copy page text", pageText));
ui.dockCopy.addEventListener("click", copier(ui.dockCopyLabel, "", pinnedText));

for (const input of ui.levels) {
  input.addEventListener("change", () => {
    const level = syncLevel();
    regrouped();
    for (const listener of levelListeners) listener(level);
  });
}
// The short form moves the strip's radio, which does the rest.
for (const input of ui.levelsCompact) {
  input.addEventListener("change", () => {
    const twin = ui.levels.find((level) => level.value === input.value);
    if (twin === undefined || twin.checked) return;
    twin.checked = true;
    twin.dispatchEvent(new Event("change"));
  });
}
syncLevel();
