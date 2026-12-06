// livre's demo page: livre (as wasm) opens the document once and analyses each page when
// it is first shown, pdf.js renders the current page underneath, and the overlay <svg>
// sits on top of the canvas.

import init, {
  default_thresholds,
  PdfDocument,
  version,
  type Layout,
  type Page,
  type StageError,
  type Thresholds,
} from "./pkg/livre_wasm.js";
import type {
  PageViewport,
  PDFDocumentLoadingTask,
  PDFDocumentProxy,
  PdfJs,
  RenderTask,
} from "./pdfjs.js";
import { drawLivreLayer } from "./overlay-livre.js";
import { drawGroundTruthLayer } from "./overlay-pdfjs.js";
import { $ } from "./dom.js";
import { mountDocumentMenu } from "./document-menu.js";
import { readSource, writeSource } from "./address.js";
import { doubleTapZoom, pinchZoom } from "./gestures.js";
import { mountPanelResizer } from "./panel-resizer.js";
import {
  onLevelSwitched,
  overlayRedrawn,
  selectedLevel,
  setLevel,
  showLayout,
  showPage,
} from "./inspector.js";
import { DEFAULT_LEVEL, type Level, readLevel, writeLevel } from "./levels.js";
import {
  mountCopy,
  mountThresholds,
  readThresholds,
  rustSnippet,
  writeThresholds,
} from "./thresholds.js";

// Pinned: pdf.js changes its API across majors. The worker must be the same version, and
// `pdfjs.d.ts` describes this one.
const PDFJS = "https://cdn.jsdelivr.net/npm/pdfjs-dist@6.5.438/build";
const pdfjs: PdfJs = await import(`${PDFJS}/pdf.min.mjs`);
pdfjs.GlobalWorkerOptions.workerSrc = `${PDFJS}/pdf.worker.min.mjs`;

const REPOSITORY = "https://github.com/bdura/livre";
// Zoom multiplies the fit-to-width scale; the buttons step through these factors.
const ZOOM_STEPS = [0.5, 0.67, 0.8, 1, 1.25, 1.5, 2, 2.5, 3, 4];
const MIN_ZOOM = 0.5;
const MAX_ZOOM = 4;
// How long the zoom shows over the page after it changes.
const ZOOM_LABEL_MS = 2000;
// Two taps this close in time (ms) and space (CSS pixels) are a double tap; a finger
// that moves farther than `TAP_SLOP` before lifting is not tapping.
const DOUBLE_TAP_MS = 300;
const DOUBLE_TAP_DISTANCE = 24;
const TAP_SLOP = 10;
// The widest a page is drawn at 100%.
const FIT_MAX_WIDTH = 768;
// Safari draws nothing on a larger canvas: past it, the page renders at a lower resolution.
const MAX_CANVAS_PIXELS = 16_000_000;
const ISSUES = `${REPOSITORY}/issues/new`;

const ui = {
  document: $("document", HTMLDivElement),
  documentButton: $("document-button", HTMLButtonElement),
  documentName: $("document-name", HTMLSpanElement),
  documentDescription: $("document-description", HTMLSpanElement),
  documentMenu: $("document-menu", HTMLDivElement),
  opened: $("opened", HTMLDivElement),
  openedEntries: $("opened-entries", HTMLDivElement),
  chooseFile: $("choose-file", HTMLButtonElement),
  open: $("open", HTMLButtonElement),
  file: $("file", HTMLInputElement),
  urlForm: $("url-form", HTMLFormElement),
  url: $("url", HTMLInputElement),
  urlLoad: $("url-load", HTMLButtonElement),
  prev: $("prev", HTMLButtonElement),
  next: $("next", HTMLButtonElement),
  page: $("page", HTMLInputElement),
  total: $("total", HTMLOutputElement),
  banners: $("banners", HTMLElement),
  dropzone: $("dropzone", HTMLElement),
  viewer: $("viewer", HTMLDivElement),
  empty: $("empty", HTMLDivElement),
  emptyExamples: $("empty-examples", HTMLButtonElement),
  emptyFile: $("empty-file", HTMLButtonElement),
  sheetArea: $("sheet-area", HTMLDivElement),
  panelResizer: $("panel-resizer", HTMLDivElement),
  panel: $("panel", HTMLElement),
  canvas: $("canvas", HTMLCanvasElement),
  overlay: $("overlay", SVGSVGElement),
  zoomOut: $("zoom-out", HTMLButtonElement),
  zoomReset: $("zoom-reset", HTMLButtonElement),
  zoomIn: $("zoom-in", HTMLButtonElement),
  zoomLabel: $("zoom-label", HTMLOutputElement),
  version: $("version", HTMLSpanElement),
  layerLivre: $("layer-livre", HTMLInputElement),
  layerPdfjs: $("layer-pdfjs", HTMLInputElement),
  more: $("more", HTMLDivElement),
  moreButton: $("more-button", HTMLButtonElement),
  moreMenu: $("more-menu", HTMLDivElement),
  moreVersion: $("more-version", HTMLParagraphElement),
  tabs: [...document.querySelectorAll<HTMLButtonElement>('[role="tab"][data-shows]')],
  countItems: $("count-items", HTMLSpanElement),
  thresholds: $("thresholds", HTMLDivElement),
  thresholdsToggle: $("thresholds-toggle", HTMLButtonElement),
  thresholdsSummary: $("thresholds-summary", HTMLSpanElement),
  thresholdsReset: $("thresholds-reset", HTMLButtonElement),
  thresholdsCopy: $("thresholds-copy", HTMLButtonElement),
  thresholdsSnippet: $("thresholds-snippet", HTMLTextAreaElement),
};

/** Everything the page knows about the loaded document. */
interface State {
  name: string | null;
  /** The document's key: a sample's file name, `file:<name>` or `link:<url>`. */
  key: string | null;
  /** The link the document was fetched from, null for a sample or a local file. */
  link: string | null;
  bytes: Uint8Array | null;
  /** The document as livre opened it; it may count fewer pages than pdf.js on failure. */
  livre: PdfDocument | null;
  /** livre's analysis of each page shown so far, by zero-based index. */
  livrePages: Map<number, Page>;
  /** Null if pdf.js could not open the file. */
  pdf: PDFDocumentProxy | null;
  /** One-based. */
  pageNumber: number;
  numPages: number;
  /**
   * The viewport of the page on screen: overlays map PDF user space to the <svg> with
   * `viewport.convertToViewportPoint(x, y)`.
   */
  viewport: PageViewport | null;
  /** A factor of the fit-to-width scale. */
  zoom: number;
  /** What livre's layer outlines, as the level switch says. */
  level: Level;
  /**
   * What `livre-layout` groups the page under: its defaults, but for those the address or
   * the strip changes. Not the document's: they stay as set across pages and documents.
   */
  thresholds: Thresholds;
  /**
   * `livre-layout`'s grouping of the current page under `thresholds`, null when livre
   * never reached the page.
   */
  layout: Layout | null;
}

// Before the state: it reads the default thresholds from the wasm module.
await init();

/** `livre-layout`'s own thresholds, which the address and the Rust snippet are relative to. */
const defaults = default_thresholds();

// From the address, before the first page is shown, so its first layout, outlines and text
// use it; and before `syncAddress` listens to the switch, which would drop `?url=` or
// `?sample=` as no document is shown yet. An unknown level leaves the switch at its default.
setLevel(readLevel(new URLSearchParams(window.location.search), DEFAULT_LEVEL));

export const state: State = {
  name: null,
  key: null,
  link: null,
  bytes: null,
  livre: null,
  livrePages: new Map(),
  pdf: null,
  pageNumber: 1,
  numPages: 0,
  viewport: null,
  zoom: 1,
  level: selectedLevel(),
  // From the address, before the first page is shown, so its first layout uses them.
  thresholds: readThresholds(new URLSearchParams(window.location.search), defaults),
  layout: null,
};

onLevelSwitched((level) => {
  state.level = level;
  syncAddress();
});

/** The rendered page an overlay draws over. */
export interface Sheet {
  pdf: PDFDocumentProxy;
  pageNumber: number;
  viewport: PageViewport;
}

/**
 * Functions drawing into the overlay after each render, on an emptied <svg> whose
 * `viewBox` matches `sheet.viewport`.
 */
export const overlays: ((svg: SVGSVGElement, sheet: Sheet) => void | Promise<void>)[] = [];

// With no DTO for the page (livre failed earlier), draw nothing: the banner explains why.
overlays.push((svg, { viewport }) => drawLivre(svg, viewport));

/** Draw livre's layer for the current page and its layout over `viewport`, if livre reached the page. */
function drawLivre(svg: SVGSVGElement, viewport: PageViewport): void {
  const page = livrePage();
  if (!page) return;
  drawLivreLayer(svg, page, viewport, state.layout);
  // The markers are new elements, after a resize say: mark them again.
  overlayRedrawn();
}

/**
 * Group the current page again under `state.thresholds`, show its text and redraw
 * livre's layer if the page is on screen. Called whenever the thresholds change.
 */
function regroup(): void {
  state.layout = layOut();
  showLayout(state.layout, state.thresholds);
  thresholdStrip.refresh();
  if (state.viewport) drawLivre(ui.overlay, state.viewport);
}

/** `livre-layout`'s grouping of the current page under `state.thresholds`, if livre reached it. */
function layOut(): Layout | null {
  return state.livre?.layout(state.pageNumber - 1, state.thresholds) ?? null;
}

// Regrouping only: the page's runs stay with livre, a slider never reads the page again.
const thresholdStrip = mountThresholds(
  {
    toggle: ui.thresholdsToggle,
    summary: ui.thresholdsSummary,
    resetAll: ui.thresholdsReset,
    copy: ui.thresholdsCopy,
    rows: ui.thresholds,
  },
  state.thresholds,
  defaults,
  () => state.layout,
  () => {
    regroup();
    syncAddress();
  },
);
mountCopy(ui.thresholdsCopy, ui.thresholdsSnippet, () => rustSnippet(state.thresholds, defaults));

// Drawn whatever livre made of the page: it is the reference livre is judged against.
overlays.push(async (svg, { pdf, pageNumber, viewport }) => {
  // Each render makes a new viewport: a stale one means a later render owns the <svg>.
  const stale = () => viewport !== state.viewport;
  try {
    const page = await pdf.getPage(pageNumber);
    if (stale()) return;
    const layer = await drawGroundTruthLayer(svg, page, viewport, () => !stale());
    if (layer) ui.countItems.textContent = String(layer.childElementCount);
  } catch (e) {
    // A load destroys the previous document mid-fetch; only a current failure matters.
    if (!stale()) throw e;
  }
});

let loadToken = 0;

/**
 * A file or link the visitor opened, kept for the menu. Not its bytes: a file is read
 * again and a link fetched again, so that only the shown document stays in memory.
 */
type Opened = { name: string; file: File } | { name: string; link: string };
// By key (`file:<name>` or `link:<url>`), in the order they were first opened.
const opened = new Map<string, Opened>();
// The pdf.js loading task of the current document: destroying it frees its worker side.
let loadingTask: PDFDocumentLoadingTask | null = null;
let renderTask: RenderTask | null = null;
// Bumped by every render call, so that only the latest one draws.
let renderGeneration = 0;

/**
 * Analyse and open `bytes`, then show `page`. They are a `sample`, or a document fetched
 * from `link` if not null, or a local file. Later loads supersede earlier ones.
 */
async function load(
  name: string,
  bytes: Uint8Array,
  {
    sample = false,
    link = null,
    page = 1,
  }: { sample?: boolean; link?: string | null; page?: number } = {},
): Promise<void> {
  const token = ++loadToken;

  const key = sample ? name : link !== null ? `link:${link}` : `file:${name}`;

  void loadingTask?.destroy();
  // livre keeps its own copy of the bytes: release it now rather than at garbage collection.
  state.livre?.free();
  Object.assign(state, {
    name,
    key,
    link,
    bytes,
    livre: new PdfDocument(bytes),
    livrePages: new Map(),
    layout: null,
    pdf: null,
    pageNumber: 1,
    numPages: 0,
    viewport: null,
    zoom: 1,
  } satisfies Partial<State>);
  ui.empty.hidden = true;
  ui.sheetArea.hidden = false;
  updateZoom();
  showSource();

  let pdfError: unknown = null;
  try {
    // pdf.js transfers the buffer it is given to its worker: hand it a copy.
    const task = pdfjs.getDocument({
      data: bytes.slice(),
      // Font program warnings are pdf.js internals, not something the visitor can act on.
      verbosity: pdfjs.VerbosityLevel.ERRORS,
    });
    loadingTask = task;
    const pdf = await task.promise;
    if (token !== loadToken) return;
    state.pdf = pdf;
    state.numPages = pdf.numPages;
  } catch (e) {
    if (token !== loadToken) return;
    pdfError = e;
  }

  await show(page, pdfError);
}

async function loadFixture(name: string, page = 1): Promise<void> {
  const response = await fetch(`./fixtures/${encodeURIComponent(name)}`);
  if (!response.ok) {
    showBanners(null, `could not fetch fixtures/${name}: HTTP ${response.status}`);
    return;
  }
  await load(name, new Uint8Array(await response.arrayBuffer()), { sample: true, page });
}

async function loadFile(file: File): Promise<void> {
  const token = loadToken;
  const key = `file:${file.name}`;
  let bytes: Uint8Array;
  try {
    bytes = new Uint8Array(await file.arrayBuffer());
  } catch {
    // The browser reads a file again on each call, and refuses once it moved or changed.
    if (opened.delete(key)) renderOpened();
    if (token !== loadToken) return;
    showBanners(
      null,
      `could not read ${file.name}: it moved or changed since it was opened. Open it again.`,
    );
    return;
  }
  if (token !== loadToken) return;
  remember(key, { name: file.name, file });
  await load(file.name, bytes);
}

/** Open the document `key`: a file read again or a link fetched again, or else a sample. */
async function loadEntry(key: string): Promise<void> {
  const entry = opened.get(key);
  if (!entry) await loadFixture(key);
  else if ("file" in entry) await loadFile(entry.file);
  else await loadUrl(entry.link);
}

/**
 * Keep an opened file or link in the menu, so that the visitor can come back to it.
 * Opening it again keeps its place.
 */
function remember(key: string, entry: Opened): void {
  opened.set(key, entry);
  renderOpened();
}

/** Fill the menu's Opened group, an entry per file or link, ticked if shown. */
function renderOpened(): void {
  ui.openedEntries.replaceChildren(
    ...[...opened].map(([key, entry]) => {
      const item = document.createElement("button");
      item.type = "button";
      item.role = "menuitemradio";
      item.tabIndex = -1;
      item.className = "menu-item";
      item.dataset.key = key;
      item.setAttribute("aria-checked", String(key === state.key));
      const tick = document.createElement("span");
      tick.className = "menu-tick";
      tick.ariaHidden = "true";
      tick.textContent = "✓";
      const name = document.createElement("span");
      name.className = "min-w-0 truncate font-medium";
      name.textContent = entry.name;
      const tag = document.createElement("span");
      tag.className =
        "ml-auto shrink-0 rounded px-1.5 text-[11px] text-zinc-600 ring-1 ring-zinc-200 dark:text-zinc-400 dark:ring-white/10";
      tag.textContent = "file" in entry ? "file" : "link";
      if ("link" in entry) item.title = entry.link;
      item.append(tick, name, tag);
      return item;
    }),
  );
  ui.opened.hidden = opened.size === 0;
}

/** The menu's sample entry for `name`, if the page offers that sample. */
function sampleEntry(name: string): HTMLElement | undefined {
  return [...ui.documentMenu.querySelectorAll<HTMLElement>("[data-sample]")].find(
    (entry) => entry.dataset.sample === name,
  );
}

/**
 * Fetch the PDF at `url` from the browser and open it. Most hosts send no CORS header,
 * which the browser reports as a bare network error: the banner suggests the way around.
 * Shows `page` once open.
 */
async function loadUrl(url: string, page = 1): Promise<void> {
  const token = loadToken;
  // Something else was opened while the link downloaded: it wins.
  const superseded = () => token !== loadToken;
  ui.urlForm.setAttribute("aria-busy", "true");
  syncLinkButton();
  try {
    let response: Response;
    try {
      response = await fetch(downloadUrl(url));
    } catch {
      if (!superseded()) {
        showBanners(
          null,
          `could not fetch ${url}: the host is unreachable or does not allow cross-origin downloads. Download the PDF and open it instead.`,
        );
      }
      return;
    }
    if (!response.ok) {
      if (!superseded()) {
        showBanners(null, `could not fetch ${url}: HTTP ${response.status}`);
      }
      return;
    }
    const bytes = new Uint8Array(await response.arrayBuffer());
    if (superseded()) return;
    const name = linkName(url);
    remember(`link:${url}`, { name, link: url });
    // Submitted from the menu, which stayed open to show the download.
    documentMenu.close();
    await load(name, bytes, { link: url, page });
  } finally {
    ui.urlForm.removeAttribute("aria-busy");
    syncLinkButton();
  }
}

/**
 * Where to download a link from. github.com sends no CORS header, but its raw host does:
 * a file page (`/owner/repo/blob/ref/path`, or `/raw/` in its place) maps onto it.
 * Anything else is fetched as given.
 */
function downloadUrl(url: string): string {
  let link: URL;
  try {
    link = new URL(url, window.location.href);
  } catch {
    return url;
  }
  const [, owner, repo, kind, ...rest] = link.pathname.split("/");
  const github = link.hostname === "github.com" || link.hostname === "www.github.com";
  if (!github || (kind !== "blob" && kind !== "raw") || rest.length < 2) return url;
  return `https://raw.githubusercontent.com/${owner}/${repo}/${rest.join("/")}`;
}

/** The file name a link points to, or its host when the path names none. */
function linkName(url: string): string {
  const { hostname, pathname } = new URL(url, window.location.href);
  const last = pathname.split("/").findLast(Boolean);
  if (!last) return hostname;
  try {
    return decodeURIComponent(last);
  } catch {
    return last;
  }
}

/**
 * Keep `?url=` or `?sample=`, `?page=`, `?level=` and the thresholds in the address bar in
 * step with the shown document, page, level and grouping, so a linked PDF or a sample can be
 * shared open at a page, seen and grouped as on screen. A local file goes without a document
 * parameter, page 1 without `?page=`, the paragraphs level without `?level=`, a default
 * threshold without its parameter.
 */
function syncAddress(): void {
  const { key, link, pageNumber } = state;
  const address = new URL(window.location.href);
  writeSource(
    address.searchParams,
    link !== null
      ? { link }
      : key !== null && sampleEntry(key) !== undefined
        ? { sample: key }
        : null,
  );
  if (pageNumber === 1) address.searchParams.delete("page");
  else address.searchParams.set("page", String(pageNumber));
  writeLevel(address.searchParams, state.level, DEFAULT_LEVEL);
  writeThresholds(address.searchParams, state.thresholds, defaults);
  window.history.replaceState(null, "", address);
}

/** Show page `n`, clamped to the pages pdf.js found. */
async function show(n: number, pdfError: unknown = null): Promise<void> {
  state.pageNumber = Math.min(Math.max(1, n), Math.max(1, state.numPages));
  updatePager();
  syncAddress();
  ui.viewer.scrollTo(0, 0);
  showBanners(
    livrePage(),
    pdfError === null ? null : `pdf.js could not open this file: ${message(pdfError)}`,
  );
  // Filled in by the pdf.js layer once it has the page's text content.
  ui.countItems.textContent = "–";
  // Not `regroup`: the viewport on screen is still the previous page's, until `render`.
  state.layout = layOut();
  showPage(livrePage(), state.layout, state.thresholds);
  thresholdStrip.refresh();
  await render();
}

/**
 * Name the shown document on the control, with what it shows (a sample's description, or
 * "file" or "link"), and tick it in the menu. The link field and `?url=` hold the link of
 * the shown document, and are emptied for any other.
 */
function showSource(): void {
  const { name, key, link } = state;
  ui.documentName.textContent = name ?? "";
  const sample = key === null ? undefined : sampleEntry(key);
  ui.documentDescription.textContent =
    sample !== undefined
      ? (sample.querySelector("[data-description]")?.textContent ?? "")
      : link !== null
        ? "link"
        : "file";
  ui.documentButton.title = link ?? "";
  for (const entry of ui.documentMenu.querySelectorAll<HTMLElement>('[role="menuitemradio"]')) {
    entry.setAttribute("aria-checked", String((entry.dataset.sample ?? entry.dataset.key) === key));
  }
  ui.url.value = link ?? "";
  syncAddress();
  syncLinkButton();
}

/**
 * The link button says what submitting would do: nothing while a download runs or when
 * the field holds the link already shown, so it reads "Shown" then.
 */
function syncLinkButton(): void {
  const busy = ui.urlForm.hasAttribute("aria-busy");
  const shown = state.link !== null && ui.url.value.trim() === state.link;
  ui.urlLoad.disabled = busy || shown;
  ui.urlLoad.textContent = busy ? "Loading…" : shown ? "Shown" : "Load";
}

/** livre's DTO for the current page, if livre got that far, analysed on first request. */
function livrePage(): Page | null {
  const { livre, livrePages, pageNumber } = state;
  const index = pageNumber - 1;
  let page = livrePages.get(index);
  if (page === undefined) {
    page = livre?.page(index);
    if (page === undefined) return null;
    livrePages.set(index, page);
  }
  return page;
}

function updatePager(): void {
  const { pageNumber, numPages } = state;
  ui.total.value = String(numPages);
  ui.page.max = String(numPages);
  ui.page.value = String(pageNumber);
  ui.page.disabled = numPages === 0;
  ui.prev.disabled = pageNumber <= 1;
  ui.next.disabled = pageNumber >= numPages;
}

async function render(): Promise<void> {
  const generation = ++renderGeneration;
  renderTask?.cancel();
  renderTask = null;

  const { pdf, pageNumber } = state;
  if (!pdf) {
    clearSheet();
    return;
  }
  // Below 1024px, under another tab, the viewer has no width: the Page tab renders on
  // showing. Until then no viewport is current, so nothing draws over the old one.
  if (viewerHidden()) {
    state.viewport = null;
    return;
  }

  // A later render, navigation or load took over; a load also destroys the old document.
  const superseded = () => generation !== renderGeneration || pdf !== state.pdf;

  let page;
  try {
    page = await pdf.getPage(pageNumber);
  } catch (e) {
    if (superseded()) return;
    throw e;
  }
  if (superseded()) return;

  const unscaled = page.getViewport({ scale: 1 });
  const viewport = page.getViewport({ scale: sheetScale(unscaled.width) });
  const dpr = Math.min(
    window.devicePixelRatio || 1,
    Math.sqrt(MAX_CANVAS_PIXELS / (viewport.width * viewport.height)),
  );

  // Drawn off-screen and swapped in, so a zoomed page never blanks while it renders.
  const canvas = document.createElement("canvas");
  canvas.id = ui.canvas.id;
  canvas.className = ui.canvas.className;
  canvas.width = Math.floor(viewport.width * dpr);
  canvas.height = Math.floor(viewport.height * dpr);
  canvas.style.width = `${viewport.width}px`;
  canvas.style.height = `${viewport.height}px`;

  const task = page.render({
    canvas,
    viewport,
    transform: dpr === 1 ? undefined : [dpr, 0, 0, dpr, 0, 0],
  });
  renderTask = task;
  try {
    await task.promise;
  } catch (e) {
    if ((e instanceof Error && e.name === "RenderingCancelledException") || superseded()) return;
    throw e;
  }
  if (renderTask === task) renderTask = null;
  if (superseded()) return;

  ui.canvas.replaceWith(canvas);
  ui.canvas = canvas;
  const { overlay } = ui;
  overlay.setAttribute("width", String(viewport.width));
  overlay.setAttribute("height", String(viewport.height));
  overlay.setAttribute("viewBox", `0 0 ${viewport.width} ${viewport.height}`);
  state.viewport = viewport;

  drawOverlays({ pdf, pageNumber, viewport });
}

/** The scale of a page `width` units wide: the viewer's width, at most `FIT_MAX_WIDTH`, times the zoom. */
function sheetScale(width: number): number {
  const style = getComputedStyle(ui.viewer);
  const room =
    ui.viewer.clientWidth - parseFloat(style.paddingLeft) - parseFloat(style.paddingRight);
  return (Math.min(room, FIT_MAX_WIDTH) / width) * state.zoom;
}

/**
 * Zoom to `target`, keeping the point at `anchor` (client coordinates) in place, or the
 * middle of the viewer. The page is stretched at once and rendered again once zooming stops.
 */
function zoomTo(target: number, anchor?: { x: number; y: number }): void {
  const zoom = Math.min(Math.max(target, MIN_ZOOM), MAX_ZOOM);
  if (zoom === state.zoom) return;
  state.zoom = zoom;
  updateZoom();
  showZoomLabel();
  if (!state.viewport) return;
  const box = ui.viewer.getBoundingClientRect();
  fitSheet(anchor ?? { x: box.left + box.width / 2, y: box.top + box.height / 2 });
  scheduleRender();
}

/**
 * Stretch the page on screen to the size `sheetScale` gives it now, without rendering it:
 * the caller schedules the render. The point at `anchor` (client coordinates) stays put;
 * without one the scroll is left as it is. Cancels the render under way, which is for the
 * old size. Does nothing before the first render.
 */
function fitSheet(anchor?: { x: number; y: number }): void {
  const viewport = state.viewport;
  if (!viewport || viewerHidden()) return;
  renderGeneration++;
  renderTask?.cancel();

  const before = ui.canvas.getBoundingClientRect();

  // The page's size in PDF units, whatever the scale it was last rendered at.
  const scale = sheetScale(viewport.width / viewport.scale);
  const width = (viewport.width / viewport.scale) * scale;
  const height = (viewport.height / viewport.scale) * scale;
  ui.canvas.style.width = `${width}px`;
  ui.canvas.style.height = `${height}px`;
  // The viewBox stays: the drawn overlay stretches with the page until it is redrawn.
  ui.overlay.setAttribute("width", String(width));
  ui.overlay.setAttribute("height", String(height));

  if (!anchor) return;
  const { x, y } = anchor;
  const after = ui.canvas.getBoundingClientRect();
  const ratio = after.width / before.width;
  ui.viewer.scrollBy(
    after.left + (x - before.left) * ratio - x,
    after.top + (y - before.top) * ratio - y,
  );
}

/** Whether the viewer is out of the layout, under the Text or the Thresholds tab. */
function viewerHidden(): boolean {
  return ui.viewer.offsetParent === null;
}

function updateZoom(): void {
  ui.zoomReset.textContent = `${Math.round(state.zoom * 100)}%`;
  ui.zoomOut.disabled = state.zoom <= MIN_ZOOM;
  ui.zoomIn.disabled = state.zoom >= MAX_ZOOM;
}

let zoomLabelTimer: ReturnType<typeof setTimeout> | undefined;

/** Show the zoom over the viewer's corner for `ZOOM_LABEL_MS`, from now. */
function showZoomLabel(): void {
  ui.zoomLabel.textContent = `${Math.round(state.zoom * 100)}%`;
  ui.zoomLabel.dataset.shown = "";
  clearTimeout(zoomLabelTimer);
  zoomLabelTimer = setTimeout(() => delete ui.zoomLabel.dataset.shown, ZOOM_LABEL_MS);
}

let renderTimer: ReturnType<typeof setTimeout> | undefined;

/** Render once the resizing or zooming that calls this has stopped. */
function scheduleRender(): void {
  clearTimeout(renderTimer);
  renderTimer = setTimeout(render, 150);
}

function clearSheet(): void {
  state.viewport = null;
  const { canvas, overlay } = ui;
  canvas.width = canvas.height = 0;
  canvas.style.width = canvas.style.height = "0";
  overlay.removeAttribute("viewBox");
  overlay.replaceChildren();
}

function drawOverlays(sheet: Sheet): void {
  ui.overlay.replaceChildren();
  for (const draw of overlays) void draw(ui.overlay, sheet);
}

/**
 * Rebuild the banner area: livre's document-level failure, the current page's
 * failure, and `other`, a message about a failure outside livre.
 */
function showBanners(page: Page | null, other: string | null): void {
  const banners: HTMLElement[] = [];
  const error = state.livre?.error;
  if (error) banners.push(stageBanner(error, null));
  if (page?.error) banners.push(stageBanner(page.error, page));
  ui.banners.replaceChildren(...banners, ...(other ? [plainBanner(other)] : []));
}

function stageBanner({ stage, message }: StageError, page: Page | null): HTMLElement {
  const where = page ? ` on page ${page.index + 1}` : "";
  const report = [
    `Stage: ${stage}${where}`,
    `File: ${state.name}`,
    `livre: ${version()}`,
    "",
    "```",
    message,
    "```",
  ].join("\n");

  const copy = document.createElement("button");
  copy.type = "button";
  copy.className = "strip-action";
  copy.textContent = "Copy details";
  copy.addEventListener("click", async () => {
    try {
      await navigator.clipboard.writeText(report);
      copy.textContent = "Copied";
    } catch {
      copy.textContent = "Copy failed";
    }
  });

  const issue = document.createElement("a");
  const issueTitle = `${stage} stage fails on ${state.name}`;
  issue.href = `${ISSUES}?title=${encodeURIComponent(issueTitle)}&body=${encodeURIComponent(report)}`;
  issue.target = "_blank";
  issue.rel = "noopener";
  issue.className = "strip-action";
  issue.textContent = "Open an issue ↗";

  const title = document.createElement("strong");
  title.className = "font-medium text-amber-950 dark:text-amber-100";
  const code = document.createElement("code");
  code.className = "rounded bg-amber-500/15 px-1 font-mono";
  code.textContent = stage;
  title.append("livre failed at the ", code, ` stage${where}.`);

  const pre = document.createElement("pre");
  pre.className =
    "mt-1 max-h-24 overflow-auto font-mono text-xs break-all whitespace-pre-wrap text-amber-900/70 dark:text-amber-200/60";
  pre.textContent = message;

  return strip([title, pre], [copy, issue]);
}

function plainBanner(text: string): HTMLElement {
  const title = document.createElement("strong");
  title.className = "font-medium text-amber-950 dark:text-amber-100";
  title.textContent = text;
  return strip([title], []);
}

/** An amber strip under the header: a warning sign, `body`, then `actions` on the right. */
function strip(body: HTMLElement[], actions: HTMLElement[]): HTMLElement {
  const banner = document.createElement("div");
  banner.className =
    "flex items-start gap-3 border-b border-amber-300/60 bg-amber-50 px-4 py-2.5 text-amber-900 dark:border-amber-500/20 dark:bg-amber-500/10 dark:text-amber-200";
  banner.setAttribute("role", "alert");

  const sign = document.createElement("span");
  sign.className = "text-amber-500 dark:text-amber-400";
  sign.setAttribute("aria-hidden", "true");
  sign.textContent = "⚠";

  const main = document.createElement("div");
  main.className = "min-w-0 flex-1";
  main.append(...body);

  const side = document.createElement("div");
  side.className = "flex shrink-0 flex-wrap gap-2";
  side.append(...actions);

  banner.append(sign, main, side);
  return banner;
}

function message(error: unknown): string {
  return error instanceof Error ? error.message : String(error);
}

/** The `version.json` the site is built with. */
interface Version {
  version: string;
  commit: string;
}

/** Show the version and commit in the footer, and in the "⋯" menu below 1024px. */
async function showVersion(): Promise<void> {
  const show = (...parts: (string | Node)[]) => {
    ui.version.replaceChildren(...parts);
    ui.moreVersion.replaceChildren(
      ...parts.map((part) => (typeof part === "string" ? part : part.cloneNode(true))),
    );
  };
  try {
    const response = await fetch("./version.json");
    if (!response.ok) return;
    const { version, commit }: Version = await response.json();
    // A dirty tree is built from the commit it started at: link to that one.
    const [hash = "", dirty] = commit.split("-");
    if (!/^[0-9a-f]{40}$/.test(hash)) {
      show(`livre ${version} · ${commit}`);
      return;
    }
    const link = document.createElement("a");
    link.href = `${REPOSITORY}/commit/${hash}`;
    link.className = "hover:text-zinc-700 dark:hover:text-zinc-300";
    link.textContent = `${hash.slice(0, 7)}${dirty ? `-${dirty}` : ""}`;
    show(`livre ${version} · `, link);
  } catch {
    // No version.json in local development: leave the footer and the menu bare.
  }
}

const documentMenu = mountDocumentMenu(ui.document, ui.documentButton, ui.documentMenu, (entry) => {
  if (entry === ui.chooseFile) ui.file.click();
  else {
    const key = entry.dataset.sample ?? entry.dataset.key;
    if (key !== undefined) void loadEntry(key);
  }
});
ui.open.addEventListener("click", () => ui.file.click());
ui.emptyFile.addEventListener("click", () => ui.file.click());
ui.emptyExamples.addEventListener("click", (event) => {
  // Not also the menu's click outside its control, which would close it at once.
  event.stopPropagation();
  documentMenu.open();
});
ui.urlForm.addEventListener("submit", (event) => {
  event.preventDefault();
  void loadUrl(ui.url.value.trim());
});
ui.url.addEventListener("input", syncLinkButton);
ui.file.addEventListener("change", () => {
  const file = ui.file.files?.[0];
  if (file) void loadFile(file);
  // Opening the same file again must fire `change` again.
  ui.file.value = "";
});
// The "⋯" menu's layer entries, named by the id of the strip's checkbox they stand for.
const layerEntries = [...ui.moreMenu.querySelectorAll<HTMLElement>("[data-layer]")];
// A class on the <svg>, not on the group, so the choice survives the redraw of each render.
// The checkboxes hold the choice; the menu's entries mirror them.
const syncLayers = () => {
  ui.overlay.classList.toggle("hide-livre", !ui.layerLivre.checked);
  ui.overlay.classList.toggle("hide-pdfjs", !ui.layerPdfjs.checked);
  for (const entry of layerEntries) {
    const box = entry.dataset.layer === ui.layerLivre.id ? ui.layerLivre : ui.layerPdfjs;
    entry.setAttribute("aria-checked", String(box.checked));
  }
};
ui.layerLivre.addEventListener("change", syncLayers);
ui.layerPdfjs.addEventListener("change", syncLayers);
syncLayers();
mountDocumentMenu(ui.more, ui.moreButton, ui.moreMenu, (entry) => {
  // The copy entry has its own listener, and the GitHub link its own `href`.
  if (entry.dataset.layer === undefined) return;
  const box = entry.dataset.layer === ui.layerLivre.id ? ui.layerLivre : ui.layerPdfjs;
  box.checked = !box.checked;
  syncLayers();
});

/**
 * Below 1024px, show the view `tab` names (the page, the text or the thresholds) under
 * the bar. A view of the moment: stored nowhere, not in the address.
 */
function selectTab(tab: HTMLButtonElement): void {
  for (const other of ui.tabs) {
    const selected = other === tab;
    other.setAttribute("aria-selected", String(selected));
    other.tabIndex = selected ? 0 : -1;
  }
  const view = tab.dataset.shows ?? "page";
  document.body.dataset.tab = view;
  if (view === "thresholds") thresholdStrip.open();
  if (view === "page") {
    // The viewer had no width while hidden: fit the page to it, then draw it at that size.
    fitSheet();
    clearTimeout(renderTimer);
    void render();
  }
}
for (const tab of ui.tabs) tab.addEventListener("click", () => selectTab(tab));
ui.tabs[0]?.parentElement?.addEventListener("keydown", (event) => {
  const at = ui.tabs.indexOf(document.activeElement as HTMLButtonElement);
  if (at === -1) return;
  const last = ui.tabs.length - 1;
  let next: number;
  if (event.key === "ArrowRight") next = at === last ? 0 : at + 1;
  else if (event.key === "ArrowLeft") next = at === 0 ? last : at - 1;
  else if (event.key === "Home") next = 0;
  else if (event.key === "End") next = last;
  else return;
  event.preventDefault();
  const tab = ui.tabs[next];
  if (tab === undefined) return;
  tab.focus();
  selectTab(tab);
});
ui.prev.addEventListener("click", () => show(state.pageNumber - 1));
ui.next.addEventListener("click", () => show(state.pageNumber + 1));
ui.page.addEventListener("change", () => show(Number(ui.page.value) || 1));

ui.dropzone.addEventListener("dragover", (event) => {
  event.preventDefault();
  ui.dropzone.dataset.dragging = "";
});
ui.dropzone.addEventListener("dragleave", (event) => {
  // `dragleave` also fires when entering a child: only leaving the zone counts.
  if (!(event.relatedTarget instanceof Node && ui.dropzone.contains(event.relatedTarget))) {
    delete ui.dropzone.dataset.dragging;
  }
});
ui.dropzone.addEventListener("drop", (event) => {
  event.preventDefault();
  delete ui.dropzone.dataset.dragging;
  const file = event.dataTransfer?.files[0];
  if (file) void loadFile(file);
});

// A drag stretches the page on every move and renders it once, on release: a render takes
// tens of milliseconds and cancels the last, so rendering as it moves would jitter.
const panelResizer = mountPanelResizer(ui.panelResizer, ui.panel, fitSheet, (now) => {
  if (!now) return scheduleRender();
  clearTimeout(renderTimer);
  void render();
});

window.addEventListener("resize", () => {
  panelResizer.fitWindow();
  fitSheet();
  scheduleRender();
});

ui.zoomIn.addEventListener("click", () =>
  zoomTo(ZOOM_STEPS.find((step) => step > state.zoom + 0.001) ?? MAX_ZOOM),
);
ui.zoomOut.addEventListener("click", () =>
  zoomTo(ZOOM_STEPS.findLast((step) => step < state.zoom - 0.001) ?? MIN_ZOOM),
);
ui.zoomReset.addEventListener("click", () => zoomTo(1));
// A trackpad pinch arrives as a wheel event with `ctrlKey` set.
ui.viewer.addEventListener(
  "wheel",
  (event) => {
    if (!event.ctrlKey && !event.metaKey) return;
    // Over the page, the browser's own zoom would scale the whole interface.
    event.preventDefault();
    const lines = event.deltaMode === WheelEvent.DOM_DELTA_LINE ? 16 : 1;
    const delta = Math.min(Math.max(event.deltaY * lines, -50), 50);
    zoomTo(state.zoom * Math.exp(-delta / 100), { x: event.clientX, y: event.clientY });
  },
  { passive: false },
);

// Touch on the viewer: two fingers pinch the page, two quick taps toggle fit-to-width and
// 2×. One finger scrolls, left to the browser (`touch-action` on `#viewer`).
const fingers = new Map<number, { x: number; y: number }>();
// The pinch under way: the zoom and the fingers' distance when the second finger landed.
let pinch: { zoom: number; distance: number } | null = null;
// Whether the touch under way (from the first finger down to the last up) is still a tap:
// one finger, not moved.
let tapping = false;
let tapStart = { x: 0, y: 0 };
let lastTap: { x: number; y: number; time: number } | null = null;
let doubleTapTime = -Infinity;

/** The first two fingers down: their distance and midpoint, in client coordinates. */
function fingerSpan(): { distance: number; middle: { x: number; y: number } } | null {
  const [a, b] = fingers.values();
  if (a === undefined || b === undefined) return null;
  return {
    distance: Math.hypot(b.x - a.x, b.y - a.y),
    middle: { x: (a.x + b.x) / 2, y: (a.y + b.y) / 2 },
  };
}

ui.viewer.addEventListener("pointerdown", (event) => {
  if (event.pointerType !== "touch") return;
  fingers.set(event.pointerId, { x: event.clientX, y: event.clientY });
  if (fingers.size === 1) {
    tapping = true;
    tapStart = { x: event.clientX, y: event.clientY };
    return;
  }
  tapping = false;
  const span = fingerSpan();
  if (fingers.size === 2 && span) pinch = { zoom: state.zoom, distance: span.distance };
});
ui.viewer.addEventListener("pointermove", (event) => {
  const finger = fingers.get(event.pointerId);
  if (!finger) return;
  finger.x = event.clientX;
  finger.y = event.clientY;
  if (Math.hypot(finger.x - tapStart.x, finger.y - tapStart.y) > TAP_SLOP) tapping = false;
  const span = fingerSpan();
  // `zoomTo` stretches the page at once and renders it once the fingers stop.
  if (pinch && span) zoomTo(pinchZoom(pinch.zoom, pinch.distance, span.distance), span.middle);
});
/** A finger lifted, or taken by the browser to scroll (`cancelled`). */
function fingerUp(event: PointerEvent, cancelled: boolean): void {
  if (!fingers.delete(event.pointerId)) return;
  if (fingers.size < 2) pinch = null;
  if (fingers.size > 0) return;
  if (!tapping || cancelled) return;
  const tap = { x: event.clientX, y: event.clientY, time: event.timeStamp };
  if (
    lastTap &&
    tap.time - lastTap.time <= DOUBLE_TAP_MS &&
    Math.hypot(tap.x - lastTap.x, tap.y - lastTap.y) <= DOUBLE_TAP_DISTANCE
  ) {
    lastTap = null;
    doubleTapTime = tap.time;
    zoomTo(doubleTapZoom(state.zoom), tap);
  } else {
    lastTap = tap;
  }
}
ui.viewer.addEventListener("pointerup", (event) => fingerUp(event, false));
ui.viewer.addEventListener("pointercancel", (event) => fingerUp(event, true));
// The first tap of a double tap pins at once, like any tap; the second only zooms, so the
// click it makes stops here, before it reaches the page's pin handler.
ui.viewer.addEventListener(
  "click",
  (event) => {
    if (event.timeStamp - doubleTapTime > DOUBLE_TAP_MS) return;
    doubleTapTime = -Infinity;
    event.stopPropagation();
  },
  { capture: true },
);

void showVersion();
// `?url=` opens a linked PDF, `?sample=` a sample, and `?page=` a page of it, so that a
// shared address shows the same document at the same page. `show` clamps a page past the
// last one. Without either, the page waits on the empty state for a sample, a file or a link.
const params = new URLSearchParams(window.location.search);
const source = readSource(params);
const linkedPage = Math.trunc(Number(params.get("page"))) || 1;
if (source !== null && "link" in source) {
  // Shown while it downloads, and left there to correct if it fails.
  ui.url.value = source.link;
  await loadUrl(source.link, linkedPage);
} else if (source !== null) {
  // Only a sample the menu offers: the address never names another path under `fixtures/`.
  if (sampleEntry(source.sample) !== undefined) await loadFixture(source.sample, linkedPage);
  else showBanners(null, `no sample is named ${source.sample}: choose one of the examples`);
}
