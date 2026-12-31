import * as THREE from "three";
import { beforeEach, describe, expect, it } from "vitest";
import type { Command } from "../commands";
import { AXIS } from "./geometry";
import { LAMP, Tools, type Placing, type Selection, type ToolSettings, type Views } from "./tools";
import { EASY_SNAP, SNAP, Spots } from "./snap";
import { mapOf } from "./testmap";
import type { World } from "./world";

// One block, 64 wide, seen from the top. One pixel is one unit, and 0 0 is in the corner.
const pane = { id: "top" as const, x: 0, y: 0, w: 500, h: 500 };
const box = new THREE.Box3(new THREE.Vector3(96, 96, 0), new THREE.Vector3(160, 160, 32));
const map = { items: [{ key: 7, kind: "brush", parent: null, sides: 6 }] };
/** The block, and one more that is not on the grid, for things to click onto. */
const data = mapOf([box, new THREE.Box3(new THREE.Vector3(301, 96, 0), new THREE.Vector3(365, 160, 32))]);
const world = {
  map,
  item: () => map.items[0],
  bounds: (keys: number[] | null) => (keys?.length ? box.clone() : new THREE.Box3()),
  owner: () => 7,
  pickFlat: (_a: number, _b: number, x: number, y: number) => (x >= 96 && x <= 160 && y >= 96 && y <= 160 ? 0 : null),
  inside: () => [7],
  boxes: () => [{ low: [96, 96, 0], high: [160, 160, 32] }],
  cast: () => null,
  spots: new Spots(data, new Map()),
  members: (keys: number[]) => new Set(keys.includes(7) ? [0] : []),
  around: (skip: Set<number>) => data.items.filter((_, i) => !skip.has(i)),
  isShown: () => true,
  sees: () => true,
} as unknown as World;

let done: Command[];
let shown: (Command | null)[];
let picked: Selection[];
let pinned: boolean[];
let placed: (Placing | null)[];
let nexts: number[];
let lines: number[];
let tools: Tools;
const views: Views = {
  world,
  ray: ({ x, y }) => new THREE.Ray(new THREE.Vector3(x, y, 9999), AXIS[2].clone().negate()),
  project: (_p, p) => [p.x, p.y],
  axes: () => ({ right: 0, up: 1, depth: 2 }),
  scaleAt: () => 1,
  facing: () => 90,
  redraw: () => {},
  preview: (c) => void shown.push(c),
  commit: (c) => void done.push(c),
  onPin: (p) => void pinned.push(p),
  onPlacing: (p) => void placed.push(p),
  onFitting: () => {},
  onLink: () => {},
  sheet: () => null,
  onNext: (by) => void nexts.push(by),
  onBrush: (b) => use({ brush: { ...tools.settings.brush, ...b } }),
  onSelect: (s) => void picked.push(s),
  onLand: (l) => use({ land: { ...tools.settings.land, ...l } }),
  onLandKey: () => {},
  onLine: (n) => void lines.push(n),
  ground: () => null,
  ahead: () => new THREE.Vector3(),
  fill: () => {},
};
const at = (x: number, y: number) => ({ pane, x, y });
const press = (code: string, key = "", shiftKey = false) => tools.key({ code, key, shiftKey, ctrlKey: false });
const drag = (x0: number, y0: number, x1: number, y1: number, shift = false) => {
  tools.down(at(x0, y0), shift);
  tools.move(at((x0 + x1) / 2, (y0 + y1) / 2), shift);
  tools.move(at(x1, y1), shift);
  tools.up(at(x1, y1), shift);
};
const use = (some: Partial<ToolSettings>) => tools.set({ ...tools.settings, ...some });
const moved = (c: Command) => (c.do === "transform" ? [c.matrix[3], c.matrix[7], c.matrix[11]] : null);

beforeEach(() => {
  [done, shown, picked, pinned, placed, nexts, lines] = [[], [], [], [], [], [], []];
  tools = new Tools(views);
});

it("selects on a click, and lets go on empty space", () => {
  drag(100, 100, 101, 100);
  drag(300, 300, 300, 300);
  expect(picked).toEqual([
    { keys: [7], faces: [] },
    { keys: [], faces: [] },
  ]);
  expect(done).toEqual([]);
});

it("drags what is selected along the grid", () => {
  tools.select({ keys: [7], faces: [] });
  drag(120, 120, 143, 119);
  expect(done.map(moved)).toEqual([[16, 0, 0]]);
  expect(shown.at(-1)).toEqual(done[0]);
});

it("clicks a corner onto a corner that is off the grid", () => {
  tools.select({ keys: [7], faces: [] });
  // Taken by its lower left corner, to within a few pixels of the other block's.
  drag(100, 100, 308, 103);
  expect(done.map(moved)).toEqual([[205, 0, 0]]);
  const free = { ...at(308, 103), other: true };
  tools.down(at(100, 100), false);
  tools.move(free, false);
  tools.up(free, false);
  expect(done.map(moved)[1]).toEqual([208, 3, 0]);
  use({ snapTo: { ...SNAP, corner: false } });
  drag(100, 100, 308, 103);
  expect(done.map(moved)[2]).toEqual([208, 0, 0]);
});

it("lines sides up with what is near", () => {
  tools.select({ keys: [7], faces: [] });
  use({ snapTo: EASY_SNAP });
  drag(120, 120, 262, 150);
  expect(done.map(moved)).toEqual([[141, 32, 0]]);
});

it("moves something from one point to another, clicked or typed", () => {
  tools.select({ keys: [7], faces: [] });
  tools.move(at(150, 150), false);
  tools.act("place");
  expect(placed.at(-1)).toMatchObject({ from: [160, 160, expect.any(Number)], to: null });
  drag(158, 158, 158, 158);
  tools.move(at(303, 98), false);
  expect(placed.at(-1)?.to?.slice(0, 2)).toEqual([301, 96]);
  drag(303, 98, 303, 98);
  expect(done.map(moved)).toEqual([[141, -64, 0]]);
  expect(placed.at(-1)).toBeNull();
  tools.act("place");
  drag(158, 158, 158, 158);
  tools.aimPlace([10, 20, 30]);
  // The mouse no longer matters.
  tools.move(at(400, 400), false);
  tools.endPlace();
  const by = moved(done[1])!;
  expect(by.slice(0, 2)).toEqual([-150, -140]);
  tools.act("place");
  expect(press("Escape")).toBe(true);
  expect([done.length, placed.at(-1)]).toEqual([2, null]);
});

it("moves by a typed amount along one axis", () => {
  tools.select({ keys: [7], faces: [] });
  tools.move(at(120, 120), false);
  tools.act("move");
  press("KeyZ");
  for (const c of "-24") press("", c);
  press("Enter");
  expect(done.map(moved)).toEqual([[0, 0, -24]]);
});

it("changes nothing after Escape", () => {
  tools.select({ keys: [7], faces: [] });
  tools.move(at(120, 120), false);
  tools.act("move");
  tools.move(at(200, 200), false);
  expect(shown.at(-1)).not.toBeNull();
  expect(press("Escape")).toBe(true);
  expect(shown.at(-1)).toBeNull();
  expect(done).toEqual([]);
  expect(press("Escape")).toBe(false);
});

it("copies with Shift", () => {
  tools.select({ keys: [7], faces: [] });
  drag(120, 120, 184, 120, true);
  expect(done).toEqual([{ do: "duplicate", keys: [7], by: [64, 0, 0] }]);
});

it("draws a block as low and high as the last selected thing", () => {
  tools.select({ keys: [7], faces: [] });
  use({ tool: "block", material: "a" });
  drag(203, 250, 262, 200);
  const [c] = done;
  if (c.do !== "addBlock") throw c;
  const ends = [0, 1, 2].map((i) => [c.low[i], c.high[i]].sort((a, b) => a - b));
  expect(ends).toEqual([
    [208, 256],
    [208, 256],
    [0, 32],
  ]);
});

it("makes no flat block", () => {
  use({ tool: "block" });
  drag(200, 200, 203, 260);
  expect(done).toEqual([]);
});

it("resizes with a handle and keeps the other side", () => {
  tools.select({ keys: [7], faces: [] });
  use({ tool: "scale" });
  drag(170, 128, 234, 128);
  // Handles need no exact hit, so find where the sides end up.
  const [c] = done;
  if (c?.do !== "transform") throw new Error("no resize");
  const x = (n: number) => c.matrix[0] * n + c.matrix[3];
  expect(x(96)).toBeCloseTo(96);
  expect(x(160)).toBeGreaterThan(200);
  expect(x(160) % 16).toBeCloseTo(0);
});

it("cuts along the drawn line", () => {
  use({ tool: "cut" });
  drag(128, 90, 128, 170);
  const [c] = done;
  if (c.do !== "cut") throw c;
  expect(c.keys).toEqual([7]);
  expect(c.point[0]).toBe(128);
  expect(Math.abs(c.normal[0])).toBe(1);
});

it("draws a room against the thing beside it", () => {
  use({ tool: "room", material: "a" });
  drag(178, 90, 338, 250);
  expect(done).toEqual([{ do: "room", low: [160, 96, 0], high: [336, 256, 160], wall: 16, material: "a" }]);
});

it("does not make a room too small to stand in", () => {
  use({ tool: "room" });
  drag(300, 300, 340, 400);
  expect(done).toEqual([]);
});

it("climbs towards where you drag", () => {
  use({ tool: "stairs", material: "a" });
  drag(400, 304, 304, 256);
  expect(done).toMatchObject([{ do: "stairs", low: [304, 256, 0], high: [400, 304, 64], up: { axis: 0, back: true } }]);
});

it("shows a player start while you point, and places it on a click", () => {
  use({ tool: "player" });
  tools.move(at(303, 303), false);
  expect(shown.at(-1)).toMatchObject({ do: "addEntity", class: "info_player_start", origin: [304, 304, 0], values: [["angles", "0 90 0"]] });
  expect(done).toEqual([]);
  tools.leave();
  expect(shown.at(-1)).toBeNull();
  drag(303, 303, 303, 303);
  expect(done).toHaveLength(1);
});

const script = (place: "point" | "line" | "area" | "selection") => use({ tool: "script", material: "m", script: { id: "a", place, values: {}, version: 0 } });
const call = (at: number[][], values = {}) => ({ do: "script", script: "a", at, keys: [], values, material: "m" });

it("keeps a script's spot while you change its settings, then puts it in the map", () => {
  script("point");
  tools.move(at(33, 30), false);
  expect(shown.at(-1)).toEqual(call([[32, 32, 0]]));
  drag(33, 30, 33, 30);
  expect([pinned, done]).toEqual([[true], []]);
  // Moving away does not move it.
  tools.move(at(300, 300), false);
  use({ script: { id: "a", place: "point", values: { Steps: 9 }, version: 0 } });
  expect(shown.at(-1)).toEqual(call([[32, 32, 0]], { Steps: 9 }));
  expect(press("Enter")).toBe(true);
  expect(done).toEqual([call([[32, 32, 0]], { Steps: 9 })]);
  expect(pinned).toEqual([true, false]);
  // Escape only lets go of the spot.
  drag(64, 64, 64, 64);
  expect(press("Escape")).toBe(true);
  expect(shown.at(-1)).toBeNull();
  expect(press("Escape")).toBe(false);
});

it("draws a line or an area for a script", () => {
  script("line");
  drag(200, 200, 263, 200);
  tools.place();
  script("area");
  drag(200, 200, 263, 230);
  tools.place();
  expect(done).toEqual([call([[208, 208, 0], [256, 208, 0]]), call([[208, 208, 0], [256, 224, 0]])]);
  // A drag that goes nowhere shows nothing.
  drag(200, 200, 201, 201);
  expect(shown.at(-1)).toBeNull();
});

it("shows right away what a script does to what is selected", () => {
  script("selection");
  expect(shown.at(-1)).toEqual(call([]));
  drag(120, 120, 120, 120);
  expect(picked).toEqual([{ keys: [7], faces: [] }]);
  tools.select(picked[0]);
  expect(shown.at(-1)).toEqual({ ...call([]), keys: [7] });
  use({ tool: "select" });
  expect(shown.at(-1)).toBeNull();
  expect(pinned).toEqual([true, false]);
});

it("gives a new lamp a fade, or it would shine just as strong at any distance", () => {
  const set = Object.fromEntries(LAMP);
  expect(Number(set._fifty_percent_distance)).toBeGreaterThan(0);
  expect(Number(set._zero_percent_distance)).toBeGreaterThan(Number(set._fifty_percent_distance));
});

it("stands a prop up, turns it with the wheel, and asks for the next one", () => {
  const box = { low: [-10, -10, -5] as [number, number, number], high: [10, 10, 30] as [number, number, number] };
  use({ tool: "entity", entity: { class: "prop_static", values: [["model", "models/a.mdl"], ["angles", "0 0 0"]], box } });
  tools.move(at(400, 400), false);
  tools.scroll(1);
  expect(shown.at(-1)).toMatchObject({ do: "addEntity", origin: [400, 400, 5], values: [["model", "models/a.mdl"], ["angles", "0 15 0"]] });
  expect(tools.scroll(-1, true)).toBe(true);
  expect(nexts).toEqual([-1]);
  drag(400, 400, 400, 400);
  drag(432, 400, 432, 400);
  // It keeps going, turned the same way.
  expect(done.map((c) => c.do === "addEntity" && [c.origin[0], c.values[1][1]])).toEqual([[400, "0 15 0"], [432, "0 15 0"]]);
});

describe("the prop brush", () => {
  const view = { ...pane, id: "3d" as const };
  const here = (x: number, y: number) => ({ pane: view, x, y });
  const box = { low: [-4, -4, 0] as [number, number, number], high: [4, 4, 8] as [number, number, number] };
  const stroke = (shift: boolean) => {
    tools.down(here(200, 200), shift);
    for (let x = 200; x <= 300; x += 20) tools.move(here(x, 200), shift);
    tools.up(here(300, 200), shift);
  };
  beforeEach(() => {
    const ground = (from: THREE.Vector3, way: THREE.Vector3) => (way.z < -0.9 ? { item: 0, side: 0, point: from.clone().setZ(0), normal: AXIS[2].clone(), distance: from.z } : null);
    const props = () => [
      { key: 20, model: "models/A.mdl", box: new THREE.Box3(new THREE.Vector3(250, 200, 0), new THREE.Vector3(258, 208, 8)) },
      { key: 21, model: "models/table.mdl", box: new THREE.Box3(new THREE.Vector3(250, 210, 0), new THREE.Vector3(258, 218, 8)) },
    ];
    tools = new Tools({ ...views, world: { ...world, cast: ground, props } as unknown as World });
    use({ tool: "brush", brush: { ...tools.settings.brush, gap: 2, mix: [{ model: "models/a.mdl", share: 1, class: "prop_static", box }] } });
  });
  it("paints many props in one go", () => {
    stroke(false);
    const [c] = done;
    expect(done.length).toBe(1);
    if (c.do !== "addEntities") throw c.do;
    expect(c.list.length).toBeGreaterThan(20);
    expect(c.list[0]).toMatchObject({ class: "prop_static", values: [["model", "models/a.mdl"], expect.anything(), ["skin", "0"], ["solid", "6"]] });
  });
  it("rubs out only props from the list", () => {
    stroke(true);
    expect(done).toEqual([{ do: "delete", keys: [20] }]);
  });
  it("changes size with the wheel", () => {
    tools.move(here(200, 200), false);
    tools.scroll(-1);
    expect(tools.settings.brush.size).toBe(147);
  });
});
