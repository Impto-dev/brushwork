import * as THREE from "three";
import { expect, it } from "vitest";
import { lineUp, readSnap, SNAP, Spots, type SnapTo } from "./snap";
import { mapOf } from "./testmap";
import { isInside, pastWalls, World } from "./world";

const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const box = (a: number[], b: number[]) => new THREE.Box3(v(a[0], a[1], a[2]), v(b[0], b[1], b[2]));
const spots = new Spots(mapOf([box([0, 0, 0], [64, 32, 16]), box([100, 0, 0], [132, 32, 16])]), new Map());
const down = (x: number, y: number) => new THREE.Ray(v(x, y, 999), v(0, 0, -1));
const any = () => true;

it("knows every corner once, and the middle of edges and sides", () => {
  const all = spots.of(new Set([0]));
  expect(all.filter((s) => s.kind === "corner")).toHaveLength(8);
  const middles = all.filter((s) => s.kind === "middle").map((s) => s.point.toArray().join());
  expect(middles).toHaveLength(18);
  expect(middles).toContain("32,0,0");
  expect(middles).toContain("32,16,16");
});

it("finds the nearest spot of the kinds you want", () => {
  const near = (x: number, y: number, some: Partial<SnapTo> = {}, wanted: (i: number) => boolean = any) => spots.near(down(x, y), () => 1, { ...SNAP, ...some }, wanted)[0]?.point.toArray().slice(0, 2);
  expect(near(70, 30)).toEqual([64, 32]);
  expect(near(70, 30, {}, (i) => i !== 0)).toBeUndefined();
  expect(near(34, 2)).toBeUndefined();
  expect(near(34, 2, { middle: true })).toEqual([32, 0]);
  // Twice as far away on screen.
  expect(spots.near(down(70, 30), () => 0.5, SNAP, any)).toHaveLength(0);
});

it("finds the spot on an edge", () => {
  const [edge] = spots.edges(down(20, -5), () => 1, any, 9);
  expect(edge.point.x).toBeCloseTo(20);
  expect(edge.point.y).toBeCloseTo(0);
  expect(spots.edges(down(20, -15), () => 1, any, 9)).toHaveLength(0);
});

it("counts the corners that fit exactly, but not its own", () => {
  const corners = [v(100, 0, 0), v(100, 32, 0), v(100, 0, 16), v(100, 32, 16), v(99, 0, 0)];
  expect(spots.meets(corners, new Set())).toHaveLength(4);
  expect(spots.meets(corners, new Set([1]))).toHaveLength(0);
});

it("lines a side up with something close by", () => {
  const others = [
    { low: [100, 0, 0], high: [132, 32, 16] },
    { low: [66, 5000, 0], high: [67, 5001, 16] },
  ];
  const guide = lineUp(box([30, 50, 0], [97, 80, 16]), others, 0, 8);
  expect(guide?.by).toBe(3);
  expect(guide?.line.map((p) => p.x)).toEqual([100, 100]);
  expect(lineUp(box([30, 50, 0], [90, 80, 16]), others, 0, 8)).toBeNull();
});

it("remembers what you ticked, and survives a damaged note", () => {
  expect(readSnap(JSON.stringify({ ...SNAP, edge: true, turn: 45 }))).toMatchObject({ edge: true, turn: 45 });
  expect(readSnap('{"grid":"x","turn":7}')).toEqual(SNAP);
  expect(readSnap("{")).toEqual(SNAP);
});

it("does not take something stuck on a house for a wall of a room", () => {
  const flat = (a: [number, number, number], b: [number, number, number]) => ({ low: a, high: b });
  const walls = [flat([0, 200, 0], [640, 216, 256]), flat([100, 184, 40], [200, 200, 200])];
  const behind = pastWalls(walls, v(150, 201, 100), v(0, -1, 0));
  expect(behind.toArray()).toEqual([150, 217, 100]);
  expect(isInside(walls, behind)).toBe(false);
});

it("knows what is behind something", () => {
  const map = mapOf([box([0, 0, 0], [16, 200, 100]), box([100, 0, 0], [116, 200, 100])]);
  const clear = new THREE.MeshBasicMaterial();
  const assets = { materials: { get: () => clear, toolsShown: true }, light: { places: () => {}, shown: false }, model: () => null };
  const world = new World(map, assets as unknown as ConstructorParameters<typeof World>[1]);
  const [eye, behind, front] = [v(-100, 100, 50), v(100, 100, 50), v(0, 0, 0)];
  expect([world.sees(eye, front, new Set()), world.sees(eye, behind, new Set())]).toEqual([true, false]);
  // Through the thing you move, over the top, and through what is not shown.
  expect([world.sees(eye, behind, new Set([0])), world.sees(v(-100, 100, 300), behind.setZ(100), new Set())]).toEqual([true, true]);
  clear.visible = false;
  expect(world.sees(eye, behind.setZ(50), new Set())).toBe(true);
});
