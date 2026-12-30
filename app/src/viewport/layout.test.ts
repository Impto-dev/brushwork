import { expect, test } from "vitest";
import { gridStep, paneAt, panesFor } from "./layout";

test("one view fills the space", () => {
  expect(panesFor("one", 800, 600)).toEqual([{ id: "3d", x: 0, y: 0, w: 800, h: 600 }]);
});

test("four views reach the edges and never overlap", () => {
  for (const [w, h] of [[800, 600], [801, 599], [903, 411]]) {
    const panes = panesFor("four", w, h);
    expect(panes.map((p) => p.id)).toEqual(["3d", "top", "front", "side"]);
    expect(Math.max(...panes.map((p) => p.x + p.w))).toBe(w);
    expect(Math.max(...panes.map((p) => p.y + p.h))).toBe(h);
    for (let x = 0; x < w; x += 7)
      for (let y = 0; y < h; y += 7) {
        const hits = panes.filter((p) => paneAt([p], x, y));
        if (hits.length > 1) throw new Error(`${x},${y} is in ${hits.length} views`);
      }
  }
});

test("a tiny window still gives usable sizes", () => {
  for (const layout of ["one", "four"] as const)
    for (const p of panesFor(layout, 0, 0)) expect(Math.min(p.w, p.h)).toBeGreaterThan(0);
});

test("the grid gets coarser as you zoom out", () => {
  expect(gridStep(0.5)).toBe(16);
  expect(gridStep(4)).toBe(64);
  expect(gridStep(100) / 100).toBeGreaterThanOrEqual(9);
});
