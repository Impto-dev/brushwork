import * as THREE from "three";
import { expect, test } from "vitest";
import type { Item, Vec3 } from "../map";
import { mapOf } from "./testmap";
import { propShapes, REST, shapeOf, Solids, Walker, type Places, type Shape } from "./walk";

const box = (low: Vec3, high: Vec3) => new THREE.Box3(new THREE.Vector3(...low), new THREE.Vector3(...high));
const FLOOR = box([-1000, -1000, -16], [1000, 1000, 0]);
const ahead = { ...REST, ahead: 1 };

function on(boxes: THREE.Box3[], more: (items: Item[]) => void = () => {}) {
  const map = mapOf(boxes);
  more(map.items);
  const places: Places = { map, moved: () => new Set(), placeOf: () => new THREE.Matrix4() };
  const solids = new Solids(places, () => null);
  return new Walker(() => solids);
}
/** Walks in the direction of X at 60 pictures a second. */
const go = (w: Walker, seconds: number, wish = ahead, yaw = 0) => {
  for (let i = 0; i < seconds * 60; i++) w.step(1 / 60, wish, yaw);
};

test("you fall to the floor, walk, and stop", () => {
  const w = on([FLOOR]);
  expect(w.stand([0, 0, 100])).toBe(true);
  expect(w.feet[2]).toBeCloseTo(0, 1);
  go(w, 1);
  expect(w.feet[0]).toBeGreaterThan(170);
  expect(w.feet[0]).toBeLessThan(201);
  go(w, 1, REST);
  expect(w.speed).toEqual([0, 0, 0]);
  expect(w.step(1 / 60, REST, 0)).toBe(false);
  expect(w.eye[2]).toBeCloseTo(64, 0);
});

test("there has to be room and a floor", () => {
  const w = on([FLOOR, box([-50, -50, 40], [50, 50, 60])]);
  expect(w.stand([0, 0, 10])).toBe(false);
  expect(w.stand([5000, 0, 10])).toBe(false);
});

test("a wall stops you, and you slide along it", () => {
  const w = on([FLOOR, box([100, -500, 0], [120, 500, 128])]);
  w.stand([0, 0, 1]);
  go(w, 2);
  expect(w.feet[0]).toBeCloseTo(84, 0);
  go(w, 1, ahead, Math.PI / 4);
  expect(w.feet[0]).toBeCloseTo(84, 0);
  expect(w.feet[1]).toBeGreaterThan(100);
});

test("in a corner you stand still", () => {
  const w = on([FLOOR, box([100, -500, 0], [120, 500, 128]), box([-500, 100, 0], [500, 120, 128])]);
  w.stand([0, 0, 1]);
  go(w, 3, ahead, Math.PI / 4);
  const at = [...w.feet];
  go(w, 1, ahead, Math.PI / 4);
  expect(w.feet[0]).toBeCloseTo(at[0], 1);
  expect(w.feet[0]).toBeLessThan(84.1);
  expect(w.feet[1]).toBeLessThan(84.1);
});

test("you climb steps of 18 and not of 19, and come down again", () => {
  for (const [high, up] of [[18, true], [19, false]] as const) {
    const w = on([FLOOR, ...[0, 1, 2].map((i) => box([60 + i * 32, -100, 0], [600, 100, high * (i + 1)]))]);
    w.stand([0, 0, 1]);
    go(w, 1.6);
    expect(w.feet[2] > 50, `${high}`).toBe(up);
    if (!up) continue;
    go(w, 2, ahead, Math.PI);
    expect(w.feet[2]).toBeCloseTo(0, 1);
    expect(w.grounded).toBe(true);
  }
});

test("a jump gets you on something of 32, once for each press", () => {
  const w = on([FLOOR]);
  w.stand([0, 0, 1]);
  let top = 0;
  let lands = 0;
  for (let i = 0; i < 180; i++) {
    const was = w.grounded;
    w.step(1 / 60, { ...REST, jump: true }, 0);
    top = Math.max(top, w.feet[2]);
    if (w.grounded && !was) lands++;
  }
  expect(top).toBeGreaterThan(31);
  expect(top).toBeLessThan(36);
  expect(lands).toBe(1);
});

test("ducking fits under a low ceiling, and you stay down there", () => {
  const w = on([FLOOR, box([50, -100, 40], [400, 100, 60])]);
  w.stand([0, 0, 1]);
  go(w, 1);
  expect(w.feet[0]).toBeLessThan(35);
  go(w, 2, { ...ahead, duck: true });
  expect(w.feet[0]).toBeGreaterThan(100);
  go(w, 0.2, REST);
  expect(w.ducked).toBe(true);
  go(w, 6, { ...ahead, run: true });
  expect(w.ducked).toBe(false);
});

const ramp = (rise: number): Shape =>
  shapeOf(
    [[50, -100, 0], [450, -100, 0], [450, -100, rise], [50, 100, 0], [450, 100, 0], [450, 100, rise]],
    [{ normal: [-rise, 0, 400], point: [50, 0, 0] }],
  )!;
const along = (more: Shape[]) => {
  const solids = { near: () => [shapeOf([[-1000, -1000, -16], [1000, 1000, 0]], [])!, ...more], update() {} } as unknown as Solids;
  return new Walker(() => solids);
};

test("you walk up a ramp and not up a cliff", () => {
  const w = along([ramp(200)]);
  w.stand([0, 0, 1]);
  go(w, 2);
  expect(w.feet[2]).toBeGreaterThan(120);
  // Standing still on it you don't slide.
  go(w, 0.5, REST);
  const at = w.feet[2];
  go(w, 1, REST);
  expect(w.feet[2]).toBeCloseTo(at, 2);
  const steep = along([ramp(800)]);
  steep.stand([0, 0, 1]);
  go(steep, 3);
  expect(steep.feet[2]).toBeLessThan(25);
});

test("zones, water and hidden things don't stop you", () => {
  const wall = box([100, -500, 0], [120, 500, 128]);
  for (const change of [
    (i: Item[]) => (i[1].hidden = true),
    (i: Item[]) => ((i[1].parent = 99), i.push({ key: 99, label: "trigger_once", values: [] } as unknown as Item)),
  ]) {
    const w = on([FLOOR, wall], change);
    w.stand([0, 0, 1]);
    go(w, 2);
    expect(w.feet[0]).toBeGreaterThan(200);
  }
});

test("a ladder takes you up", () => {
  const ladder = { ...shapeOf([[90, -20, 0], [100, 20, 200]], [])!, ladder: true };
  const wall = shapeOf([[100, -100, 0], [300, 100, 200]], [])!;
  const w = along([ladder, wall]);
  w.stand([0, 0, 1]);
  go(w, 3);
  expect(w.feet[2]).toBeGreaterThan(195);
  expect(w.feet[0]).toBeGreaterThan(100);
});

test("a lift takes you up", () => {
  let high = 0;
  const solids = { near: () => [shapeOf([[-100, -100, high - 16], [100, 100, high]], [])!] } as unknown as Solids;
  const w = new Walker(() => solids);
  w.stand([0, 0, 1]);
  for (; high < 100; high += 1.5) w.step(1 / 60, REST, 0);
  go(w, 0.1, REST);
  expect(w.feet[2]).toBeCloseTo(high, 0);
});

test("falling out of the map brings you back", () => {
  const w = on([box([-50, -50, -16], [50, 50, 0])]);
  w.stand([0, 0, 1]);
  go(w, 1, { ...ahead, run: true });
  expect(w.grounded).toBe(false);
  go(w, 6, REST);
  expect(w.grounded).toBe(true);
  expect(Math.abs(w.feet[2])).toBeLessThan(1);
});

test("a turned prop is as wide as it looks", () => {
  const cube = [0, 1].flatMap((x) => [0, 1].flatMap((y) => [0, 1].map((z): Vec3 => [x * 64 - 32, y * 64 - 32, z * 64])));
  const [s] = propShapes([cube], new THREE.Matrix4().makeRotationZ(Math.PI / 4).setPosition(200, 0, 0));
  expect(s.low[0]).toBeCloseTo(200 - 45.25, 1);
  const w = along([s]);
  w.stand([0, 40, 1]);
  go(w, 1.5);
  // Past the point of it, along the slanted side.
  expect(w.feet[1]).toBeGreaterThan(42);
});

test("a prop stops you as soon as its file is there, also when it moves", () => {
  const map = mapOf([FLOOR]);
  map.items.push({ key: 50, parent: null, label: "prop_static", model: "models/crate.mdl", origin: [100, 0, 0], values: [], materials: [], hidden: false } as unknown as Item);
  const at = new THREE.Matrix4().setPosition(100, 0, 0);
  const moved = new Set<number>();
  let file: Vec3[][] | null = null;
  const solids = new Solids({ map, moved: () => moved, placeOf: () => at }, () => file);
  const w = new Walker(() => solids);
  const far = () => {
    w.stand([0, 0, 1]);
    solids.update();
    go(w, 2);
    return w.feet[0];
  };
  expect(far()).toBeGreaterThan(300);
  file = [[0, 1].flatMap((x) => [0, 1].flatMap((y) => [0, 1].map((z): Vec3 => [x * 40 - 20, y * 40 - 20, z * 40])))];
  expect(far()).toBeCloseTo(64, 0);
  at.setPosition(200, 0, 0);
  moved.add(1);
  expect(far()).toBeCloseTo(164, 0);
});

test("slow and fast computers walk as far", () => {
  const far = [20, 144].map((rate) => {
    const w = on([FLOOR]);
    w.stand([0, 0, 1]);
    for (let i = 0; i < rate * 2; i++) w.step(1 / rate, ahead, 0);
    return w.feet[0];
  });
  expect(Math.abs(far[0] - far[1])).toBeLessThan(3);
});
