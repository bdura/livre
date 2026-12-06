// The separator between the page and the panel, which sets the panel's width.

import { PANEL_DEFAULT, PANEL_MIN, clampPanel, loadPrefs, savePrefs } from "./prefs.js";

/** Arrow keys step the separator this many CSS pixels. */
const STEP = 16;
/** Shift and an arrow step the separator this many CSS pixels. */
const BIG_STEP = 64;

/** The separator once mounted, as the page drives it on window resize. */
export interface PanelResizer {
  /** Clamp the chosen width to the window as it is now, without saving it. */
  fitWindow(): void;
}

/**
 * Wire `separator` to resize `panel` through its `--panel-width` property, starting at the
 * stored width clamped to the window. Dragging the separator sets the width; ArrowLeft and
 * ArrowRight move the separator STEP pixels the way they point, so left widens the panel,
 * BIG_STEP with Shift; Home narrows the panel to PANEL_MIN, End widens it to the most the
 * window allows; a double-click resets it to PANEL_DEFAULT. The width is saved to the prefs
 * when a drag ends, after each key step and after a reset; fitting the window never saves.
 * `stretch` runs after every change of width, to stretch the page without rendering it; then
 * `settle(true)` when a drag ends, to render at once, or `settle(false)` after a key step or
 * a reset, to render once the steps stop.
 */
export function mountPanelResizer(
  separator: HTMLElement,
  panel: HTMLElement,
  stretch: () => void,
  settle: (now: boolean) => void,
): PanelResizer {
  // The width last chosen, and the width shown: the chosen one clamped to the window, so
  // that a window narrowed then widened again gives the chosen width back.
  let chosen = loadPrefs().panelWidth ?? PANEL_DEFAULT;
  let shown = 0;

  /** Show `chosen` clamped to the window; whether the width changed. */
  const show = (): boolean => {
    const width = Math.round(clampPanel(chosen, window.innerWidth));
    separator.setAttribute("aria-valuemin", String(PANEL_MIN));
    separator.setAttribute(
      "aria-valuemax",
      String(Math.round(clampPanel(Infinity, window.innerWidth))),
    );
    separator.setAttribute("aria-valuenow", String(width));
    if (width === shown) return false;
    shown = width;
    panel.style.setProperty("--panel-width", `${width}px`);
    return true;
  };

  /** Choose `wanted`, clamped, and stretch the page if the width changed. */
  const choose = (wanted: number): void => {
    chosen = clampPanel(wanted, window.innerWidth);
    if (show()) stretch();
  };

  show();

  // Where the drag began: the pointer's x and the width shown then.
  let drag: { x: number; width: number } | null = null;

  separator.addEventListener("pointerdown", (event) => {
    if (event.button !== 0) return;
    // No text selection while dragging.
    event.preventDefault();
    separator.setPointerCapture(event.pointerId);
    separator.dataset.dragging = "";
    drag = { x: event.clientX, width: shown };
  });
  separator.addEventListener("pointermove", (event) => {
    // The panel lies right of the separator: moving it left widens the panel.
    if (drag) choose(drag.width + drag.x - event.clientX);
  });
  const end = (): void => {
    if (!drag) return;
    drag = null;
    delete separator.dataset.dragging;
    savePrefs({ panelWidth: shown });
    settle(true);
  };
  separator.addEventListener("pointerup", end);
  separator.addEventListener("pointercancel", end);
  separator.addEventListener("lostpointercapture", end);

  const step = (wanted: number): void => {
    choose(wanted);
    savePrefs({ panelWidth: shown });
    settle(false);
  };
  separator.addEventListener("keydown", (event) => {
    const by = event.shiftKey ? BIG_STEP : STEP;
    // Arrows move the separator the way they point, so left widens the panel.
    const wanted = {
      ArrowLeft: shown + by,
      ArrowRight: shown - by,
      Home: PANEL_MIN,
      End: Infinity,
    }[event.key];
    if (wanted === undefined) return;
    event.preventDefault();
    step(wanted);
  });
  separator.addEventListener("dblclick", () => step(PANEL_DEFAULT));

  return { fitWindow: () => void show() };
}
