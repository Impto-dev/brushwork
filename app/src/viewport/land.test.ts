import * as THREE from "three";
import { beforeEach, describe, expect, it, vi } from "vitest";
import type { Command } from "../commands";
import type { MapData } from "../map";
import { AXIS } from "./geometry";
import { bend, between, greys, hasLand, howOf, LAND, landWith, readLand, texturesOf, type LandSettings } from "./land";
import { mapOf } from "./testmap";
import { Tools, type Views } from "./tools";
import type { World } from "./world";

const box = (x: number, y: number) => new THREE.Box3(new THREE.Vector3(x, y, -16), new THREE.Vector3(x + 256, y + 256, 0));
/** Two pieces that touch, and one far away. The last block is no terrain. */
const map: MapData = mapOf([box(0, 0), box(256, 0), box(2000, 0), box(0, 256)]);
map.items.forEach((item, i) => (item.land = i < 3 ? [5] : []));

describe("land", () => {
  it("knows which pieces belong together", () => {
    expect(landWith(map, null)?.keys).toEqual([7, 8]);
    expect(landWith(map, 9)).toEqual({ keys: [9], faces: [{ key: 9, side: 5 }], material: "a" });
    expect(hasLand(map)).toBe(true);
    expect(hasLand(mapOf([]))).toBe(false);
    expect(landWith(mapOf([]), null)).toBeNull();
  });

  it("names both textures", () => {
    expect(texturesOf("nature/blendgrassdirt01")).toEqual(["Grass", "Dirt"]);
    expect(texturesOf("nature/blendsandrock004a")).toEqual(["Sand", "Rock"]);
    expect(texturesOf("nature/blendx9")).toEqual(["First texture", "Second texture"]);
    expect(texturesOf("")).toEqual(["First texture", "Second texture"]);
  });

  it("changes what the brush does with Shift and Ctrl", () => {
    expect(howOf(LAND, false, false)).toBe("raise");
    expect(howOf(LAND, true, false)).toBe("lower");
    expect(howOf(LAND, false, true)).toBe("smooth");
    const paint: LandSettings = { ...LAND, part: "paint" };
    expect(howOf(paint, false, true)).toBe("second");
    expect(howOf(paint, true, false)).toBe("first");
    expect(howOf({ ...paint, second: false }, true, false)).toBe("second");
  });

  it("puts dabs at even steps", () => {
    const [a, b] = [new THREE.Vector3(), new THREE.Vector3(35, 0, 0)];
    expect(between(a, b, 10).map((p) => p.x)).toEqual([10, 20, 30].map((n) => expect.closeTo(n)));
    expect(between(a, a, 10)).toEqual([]);
  });

  it("bends a path through its points", () => {
    const line = bend([[0, 0, 0], [100, 50, 0], [200, 0, 0]], 4);
    expect(line).toHaveLength(9);
    expect(line[4].toArray()).toEqual([100, 50, 0]);
    expect(line[2].y).toBeGreaterThan(20);
  });

  it("reads a picture as heights", () => {
    expect(greys(new Uint8ClampedArray([50, 50, 50, 255, 150, 150, 150, 255, 100, 100, 100, 255]))).toEqual([0, 1, 0.5]);
    expect(greys(new Uint8ClampedArray([9, 9, 9, 255, 9, 9, 9, 255]))).toEqual([0, 0]);
  });

  it("does not trust what was saved", () => {
    expect(readLand(null)).toEqual(LAND);
    expect(readLand("{nonsense")).toEqual(LAND);
    const odd = readLand(JSON.stringify({ part: "new", how: "explode", size: 1e9, fresh: { form: "picture", width: 777, seed: -3 }, path: { kind: "moon", width: "wide" } }));
    expect(odd).toEqual({ ...LAND, size: 4096, fresh: { ...LAND.fresh, seed: 0 } });
    expect(readLand(JSON.stringify({ ...LAND, how: "rough", size: 100 }))).toEqual({ ...LAND, how: "rough", size: 100 });
  });
});

// Seen from the top, one pixel is one unit. The ground is flat at 0, and terrain left of x = 512.
const pane = { id: "3d" as const, x: 0, y: 0, w: 900, h: 500 };
const at = (x: number, y: number, other = false) => ({ pane, x, y, other });
let done: Command[];
let shown: (Command | null)[];
let lines: number[];
let tools: Tools;
const world = {
  map,
  owner: () => 7,
  bounds: () => new THREE.Box3(new THREE.Vector3(0, 0, -16), new THREE.Vector3(512, 256, 0)),
  boxes: () => map.items,
  isLand: (h: { item: number }) => h.item === 0,
  cast: (from: THREE.Vector3) => ({ item: from.x < 512 ? 0 : 3, side: 5, point: from.clone().setZ(0), normal: AXIS[2].clone(), distance: from.z }),
} as unknown as World;
const views = {
  world,
  ray: ({ x, y }: { x: number; y: number }) => new THREE.Ray(new THREE.Vector3(x, y, 9999), AXIS[2].clone().negate()),
  project: (_: unknown, p: THREE.Vector3) => [p.x, p.y],
  axes: () => null,
  scaleAt: () => 1,
  redraw: () => {},
  preview: (c: Command | null) => void shown.push(c),
  commit: (c: Command) => void done.push(c),
  onLand: (l: Partial<LandSettings>) => use(l),
  onLandKey: () => {},
  onLine: (n: number) => void lines.push(n),
  onSelect: () => {},
  ground: () => null,
  fill: () => {},
} as unknown as Views;
const use = (land: Partial<LandSettings>) => tools.set({ ...tools.settings, tool: "terrain", land: { ...tools.settings.land, ...land } });
const click = (x: number, y: number) => {
  tools.down(at(x, y), false);
  tools.up(at(x, y), false);
};
const key = (code: string) => tools.key({ code, key: "", shiftKey: false, ctrlKey: false });

describe("the terrain tool", () => {
  beforeEach(() => {
    vi.useFakeTimers();
    [done, shown, lines] = [[], [], []];
    tools = new Tools(views);
    use({ part: "shape", size: 100 });
  });

  it("shapes along a stroke, and goes on while you hold still", () => {
    tools.down(at(100, 100), false);
    tools.move(at(150, 100), false);
    vi.advanceTimersByTime(130 * 5);
    tools.up(at(150, 100), false);
    const [c] = done;
    if (c.do !== "sculpt") throw c;
    expect(c.how).toBe("raise");
    expect(c.dabs.length).toBeGreaterThanOrEqual(10);
    expect(c.dabs.at(-1)).toEqual([150, 100, 0]);
    // Nothing goes on after letting go.
    const { length } = shown;
    vi.advanceTimersByTime(2000);
    expect(shown).toHaveLength(length);
  });

  it("smooths with Ctrl, lowers with Shift, and changes nothing after Escape", () => {
    tools.down(at(100, 100, true), false);
    tools.up(at(100, 100, true), false);
    tools.down(at(100, 100), true);
    tools.up(at(100, 100), true);
    expect(done.map((c) => c.do === "sculpt" && c.how)).toEqual(["smooth", "lower"]);
    tools.down(at(100, 100), false);
    key("Escape");
    tools.up(at(100, 100), false);
    expect(done).toHaveLength(2);
    expect(shown.at(-1)).toBeNull();
  });

  it("leaves other blocks alone", () => {
    click(700, 100);
    expect(done).toEqual([]);
  });

  it("changes the size with the wheel", () => {
    tools.move(at(100, 100), false);
    expect(tools.scroll(-1)).toBe(true);
    expect(tools.settings.land.size).toBe(115);
  });

  it("draws a path point by point", () => {
    use({ part: "path" });
    click(50, 50);
    expect(shown.filter(Boolean)).toEqual([]);
    click(200, 60);
    click(300, 200);
    expect(lines).toEqual([1, 2, 3]);
    // Move the middle one, then lift nothing.
    tools.down(at(202, 62), false);
    tools.move(at(210, 100), false);
    tools.up(at(210, 100), false);
    expect(done).toEqual([]);
    key("Backspace");
    expect(key("Enter")).toBe(true);
    expect(done).toEqual([expect.objectContaining({ do: "path", points: [[50, 50, 0], [210, 100, 0]], lifts: [0, 0], dig: 0 })]);
    expect(lines.at(-1)).toBe(0);
  });

  it("puts a dragged point back on Escape, and then drops the path", () => {
    use({ part: "path" });
    click(50, 50);
    click(200, 60);
    tools.down(at(200, 60), false);
    tools.move(at(260, 160), false);
    key("Escape");
    expect(shown.at(-1)).toMatchObject({ points: [[50, 50, 0], [200, 60, 0]] });
    key("Escape");
    expect(shown.at(-1)).toBeNull();
    expect(key("Escape")).toBe(false);
  });

  it("shows new land beside the map until you make it", () => {
    use({ part: "new" });
    const first = shown.at(-1);
    if (first?.do !== "addLand") throw first;
    expect(first.middle[0] - first.width / 2).toBeGreaterThanOrEqual(512);
    tools.down(at(100, 100), false);
    tools.move(at(230, 100), false);
    tools.up(at(230, 100), false);
    expect(done).toEqual([]);
    use({ fresh: { ...LAND.fresh, form: "crater" } });
    expect(shown.at(-1)).toMatchObject({ form: "crater", middle: [first.middle[0] + 128, first.middle[1], first.middle[2]] });
    tools.place();
    expect(done).toHaveLength(1);
    // Going to another part drops land that was not made.
    use({ part: "shape" });
    use({ part: "new" });
    use({ part: "shape" });
    expect(shown.at(-1)).toBeNull();
    expect(done).toHaveLength(1);
  });
});
