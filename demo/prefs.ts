// The page's display preferences, kept in `localStorage` under one key. Documents are never
// stored and views live in the address: a preference is what would not travel with a shared
// link. The parsing and clamping are DOM-free and tested under Node.

/** The `localStorage` key holding every preference, as one JSON object. */
export const PREFS_KEY = "livre-demo:prefs";

/**
 * The display preferences, as stored under PREFS_KEY; every field is optional, absent when
 * unset or unreadable.
 */
export interface Prefs {
  /** The panel's width beside the page, in CSS pixels, as last set. */
  panelWidth?: number;
}

/** The narrowest the panel gets, in CSS pixels. */
export const PANEL_MIN = 260;
/** The widest the panel gets, as a fraction of the window's width. */
export const PANEL_MAX_FRACTION = 0.65;
/** The panel's width before any is chosen, in CSS pixels. */
export const PANEL_DEFAULT = 360;

/** The JSON object in `raw`, or null if it holds none. */
function storedObject(raw: string | null): Record<string, unknown> | null {
  if (!raw) return null;
  let value: unknown;
  try {
    value = JSON.parse(raw);
  } catch {
    return null;
  }
  if (typeof value !== "object" || value === null || Array.isArray(value)) return null;
  return value as Record<string, unknown>;
}

/** The prefs in `raw` (a stored string or null); anything unreadable is dropped. */
export function parsePrefs(raw: string | null): Prefs {
  const stored = storedObject(raw);
  const prefs: Prefs = {};
  const width = stored?.panelWidth;
  if (typeof width === "number" && Number.isFinite(width)) prefs.panelWidth = width;
  return prefs;
}

/**
 * `width` clamped between PANEL_MIN and PANEL_MAX_FRACTION of `windowWidth`. In a window so
 * narrow that the fraction is below the minimum, the minimum wins.
 */
export function clampPanel(width: number, windowWidth: number): number {
  return Math.max(PANEL_MIN, Math.min(width, windowWidth * PANEL_MAX_FRACTION));
}

/** The stored string, or null where storage is missing or throws (private modes). */
function readStored(): string | null {
  try {
    return globalThis.localStorage.getItem(PREFS_KEY);
  } catch {
    return null;
  }
}

/** The stored prefs; a missing, unreadable or throwing storage reads as `{}`. */
export function loadPrefs(): Prefs {
  return parsePrefs(readStored());
}

/**
 * Store `prefs` over the stored ones, keeping the keys this page does not know. Saves
 * nothing where storage is missing or throws.
 */
export function savePrefs(prefs: Prefs): void {
  try {
    const stored = storedObject(readStored()) ?? {};
    globalThis.localStorage.setItem(PREFS_KEY, JSON.stringify({ ...stored, ...prefs }));
  } catch {
    // A storage that refuses is treated as absent: the preference lasts this visit only.
  }
}
