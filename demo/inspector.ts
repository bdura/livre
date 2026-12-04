// The inspector beside the page: its counts, the text object list, the Run tab and the
// tabs themselves, the level switch, and the hover and pin of runs from the list and from
// the overlay.
//
// The page tells it when the shown page changes (`showPage`) and when livre's layer was
// drawn again (`overlayRedrawn`); it reads the overlay's markers by their `data-run` and
// `data-object`, as `overlay-livre.ts` writes them.

import type { Page, Run } from "./pkg/livre_wasm.js";
import { $ } from "./dom.js";
import { drawnSize } from "./run-geometry.js";
import { isLevel, LEVELS, type Level } from "./levels.js";

/** A run by its index in `page.runs`. */
export type RunIndex = number;

const ui = {
  overlay: $("overlay", SVGSVGElement),
  tabs: [...document.querySelectorAll<HTMLButtonElement>('[role="tab"]')],
  tabRun: $("tab-run", HTMLButtonElement),
  tabObjects: $("tab-objects", HTMLButtonElement),
  objects: $("objects", HTMLOListElement),
  objectsCount: $("objects-count", HTMLSpanElement),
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
// The run the inspector keeps showing.
let pinned: RunIndex | null = null;
// The run under the pointer and the text object hovered in the list.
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

/** Show `page`, the page now on screen, releasing any pinned, hovered or highlighted run. */
export function showPage(shown: Page | null): void {
  page = shown;
  pinned = null;
  hoveredRun = null;
  highlightedObject = null;
  showInspector();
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

/** Refill the inspector for the current page: counts, text object list, run panel. */
function showInspector(): void {
  const objects = page ? textObjects(page) : [];
  // A dash, not 0, when livre never reached the page.
  ui.countRuns.textContent = page ? String(page.runs.length) : "–";
  ui.countObjects.textContent = page ? String(objects.length) : "–";
  ui.objectsCount.textContent = String(objects.length);

  ui.objects.replaceChildren(
    ...objects.map(({ object, runs: indices }) => {
      const runs = indices.flatMap((index) => page?.runs[index] ?? []);
      const item = document.createElement("li");
      item.dataset.object = String(object);

      // Runs are joined as shown: no gap threshold decides yet where a space falls between them.
      const text = JSON.stringify(runs.map((run) => run.text).join(""));
      const count = `${runs.length} run${runs.length === 1 ? "" : "s"}`;
      const row = listRow(String(object + 1), text, count);

      const details = document.createElement("details");
      details.className = "group";
      const summary = document.createElement("summary");
      summary.className = "cursor-pointer list-none [&::-webkit-details-marker]:hidden";
      const chevron = document.createElement("span");
      chevron.className =
        "w-3 shrink-0 text-zinc-400 transition-transform group-open:rotate-90 dark:text-zinc-600";
      chevron.textContent = "›";
      row.prepend(chevron);
      summary.append(row);

      const list = document.createElement("ol");
      list.className = "pl-6";
      list.append(
        ...runs.map((run, position) => {
          const line = document.createElement("li");
          const button = document.createElement("button");
          button.type = "button";
          button.className = "block w-full text-left";
          button.dataset.object = String(object);
          button.dataset.run = String(indices[position]);
          button.append(
            listRow(String(position + 1), JSON.stringify(run.text), String(round(drawnSize(run)))),
          );
          line.append(button);
          return line;
        }),
      );

      details.append(summary, list);
      item.append(details);
      return item;
    }),
  );

  showRun(null);
}

/** A line of the text object list: a number, some text truncated to fit, a note on the right. */
function listRow(number: string, text: string, note: string): HTMLDivElement {
  const row = document.createElement("div");
  row.className =
    "flex items-baseline gap-3 rounded-lg px-2.5 py-1.5 hover:bg-zinc-100 dark:hover:bg-white/5 [[data-active]_&]:bg-livre/10";

  const index = document.createElement("span");
  index.className =
    "w-8 shrink-0 text-right font-mono text-xs text-zinc-400 tabular-nums dark:text-zinc-600";
  index.textContent = number;

  const content = document.createElement("span");
  content.className = "min-w-0 flex-1 truncate font-mono text-xs text-zinc-800 dark:text-zinc-200";
  content.textContent = text;

  const aside = document.createElement("span");
  aside.className = "shrink-0 text-xs text-zinc-400 tabular-nums dark:text-zinc-500";
  aside.textContent = note;

  row.append(index, content, aside);
  return row;
}

/** Show the run at `index` in the Run tab, or the empty state. */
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
  ui.runObject.dataset.run = String(index);
  ui.runPlace.textContent = ` · run ${siblings.indexOf(index) + 1} of ${siblings.length}`;
}

/** Mark the run at `index` both on the page and in the text object list. */
function markActiveRun(index: RunIndex | null): void {
  for (const marker of ui.overlay.querySelectorAll("g.livre .run.active"))
    marker.classList.remove("active");
  for (const line of ui.objects.querySelectorAll<HTMLElement>("[data-active]"))
    delete line.dataset.active;
  if (index === null) return;
  const place = `[data-run="${index}"]`;
  ui.overlay.querySelector(`g.livre .run${place}`)?.classList.add("active");
  const line = ui.objects.querySelector<HTMLElement>(`button${place}`);
  if (line) line.dataset.active = "";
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

/** Open the text object of the run at `index` in its tab, with the run's line in view. */
function revealRun(index: RunIndex): void {
  const run = page?.runs[index];
  if (!run) return;
  selectTab(ui.tabObjects);
  const item = ui.objects.querySelector(`li[data-object="${run.text_object}"]`);
  const details = item?.querySelector("details");
  if (details) details.open = true;
  const line = item?.querySelector<HTMLButtonElement>(`button[data-run="${index}"]`);
  line?.scrollIntoView({ block: "nearest" });
  line?.focus({ preventScroll: true });
}

/** Pin the run at `index`, or release it if it is already pinned, and show it. */
function pinRun(index: RunIndex): void {
  pinned = index === pinned ? null : index;
  showRun(index);
  selectTab(ui.tabRun);
}

/** The index of the run whose marker `target` belongs to, if any. */
function markerRunIndex(target: EventTarget | null): RunIndex | null {
  if (!(target instanceof Element)) return null;
  const marker = target.closest<SVGGElement>("g.livre .run");
  if (!marker) return null;
  return Number(marker.dataset.run);
}

/** The index of the run whose line `target` belongs to in the list, or of the Run tab's link. */
function listRunIndex(target: EventTarget | null): RunIndex | null {
  if (!(target instanceof Element)) return null;
  const line = target.closest<HTMLElement>("[data-object][data-run]");
  if (!line) return null;
  return Number(line.dataset.run);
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

ui.objects.addEventListener("pointerover", (event) => {
  if (!(event.target instanceof Element)) return;
  const item = event.target.closest<HTMLLIElement>("li[data-object]");
  if (item) highlightHull(Number(item.dataset.object));
  hoveredRun = listRunIndex(event.target);
  showRun(hoveredRun ?? pinned);
});
ui.objects.addEventListener("pointerleave", () => {
  highlightHull(null);
  hoveredRun = null;
  showRun(pinned);
});
ui.objects.addEventListener("click", (event) => {
  const index = listRunIndex(event.target);
  if (index !== null) pinRun(index);
});
ui.runObject.addEventListener("click", () => {
  const index = listRunIndex(ui.runObject);
  if (index !== null) revealRun(index);
});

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
    for (const listener of levelListeners) listener(level);
  });
}
syncLevel();
