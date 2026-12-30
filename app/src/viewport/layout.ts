export type PaneId = "3d" | "top" | "front" | "side";
export type ViewLayout = "one" | "four";

export interface Pane {
  id: PaneId;
  /** CSS pixels from the top left of the viewport. */
  x: number;
  y: number;
  w: number;
  h: number;
}

const GAP = 3;

export function panesFor(layout: ViewLayout, w: number, h: number): Pane[] {
  if (layout === "one") return [{ id: "3d", x: 0, y: 0, w: Math.max(1, w), h: Math.max(1, h) }];
  const left = Math.max(1, Math.floor((w - GAP) / 2));
  const top = Math.max(1, Math.floor((h - GAP) / 2));
  const right = Math.max(1, w - left - GAP);
  const bottom = Math.max(1, h - top - GAP);
  return [
    { id: "3d", x: 0, y: 0, w: left, h: top },
    { id: "top", x: left + GAP, y: 0, w: right, h: top },
    { id: "front", x: 0, y: top + GAP, w: left, h: bottom },
    { id: "side", x: left + GAP, y: top + GAP, w: right, h: bottom },
  ];
}

export function paneAt(panes: Pane[], x: number, y: number): Pane | undefined {
  return panes.find((p) => x >= p.x && x < p.x + p.w && y >= p.y && y < p.y + p.h);
}

/** The finest power-of-two grid whose lines are at least `minPx` apart on screen. */
export function gridStep(unitsPerPx: number, base = 16, minPx = 9): number {
  let step = base;
  while (step / unitsPerPx < minPx && step < 1 << 20) step *= 2;
  return step;
}
