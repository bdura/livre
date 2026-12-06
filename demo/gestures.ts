// The zoom a touch gesture on the page asks for. DOM-free: the viewer tracks the fingers,
// these turn them into a zoom, and `zoomTo` clamps it.

/**
 * The zoom after a pinch from `startDistance` to `distance` (any one unit), from
 * `startZoom`: the zoom scales with the distance between the fingers. A zero start
 * distance, two fingers on one point, keeps `startZoom`.
 */
export function pinchZoom(startZoom: number, startDistance: number, distance: number): number {
  if (startDistance <= 0) return startZoom;
  return startZoom * (distance / startDistance);
}

/** Double tap: fit-to-width (zoom 1) unless already there, then 2×. */
export function doubleTapZoom(zoom: number): number {
  return zoom === 1 ? 2 : 1;
}
