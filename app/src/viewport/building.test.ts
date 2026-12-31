import * as THREE from "three";
import { beforeAll, describe, expect, it } from "vitest";
import type { Item, MapData, Vec3 } from "../map";
import type { Assets } from "./assets";
import { Light } from "./light";
import { hang, joinRooms, openingAt } from "./building";
import { World } from "./world";

type Box = [low: Vec3, high: Vec3];

/** The six walls the editor makes for a room. */
function room(low: Vec3, high: Vec3): Box[] {
  const [x, y, z, X, Y, Z] = [...low, ...high];
  return [
    [[X - 16, y, z], [X, Y, Z]],
    [[x, y, z], [x + 16, Y, Z]],
    [[x + 16, Y - 16, z], [X - 16, Y, Z]],
    [[x + 16, y, z], [X - 16, y + 16, Z]],
    [[x + 16, y + 16, Z - 16], [X - 16, Y - 16, Z]],
    [[x + 16, y + 16, z], [X - 16, Y - 16, z + 16]],
  ];
}

function world(boxes: Box[]): World {
  const [vertices, indices, faces, items]: [number[], number[], number[], Item[]] = [[], [], [], []];
  boxes.forEach(([low, high], n) => {
    items.push({ key: n + 1, kind: "brush", parent: null, hidden: false, low, high, sides: 6, materials: [0], edges: [0, 0], label: "", model: "", origin: null } as unknown as Item);
    for (let side = 0; side < 6; side++) {
      const [i, up] = [side >> 1, side % 2 === 1];
      const [j, k] = [(i + 1) % 3, (i + 2) % 3];
      const first = vertices.length / 9;
      for (const [a, b] of [[0, 0], [1, 0], [1, 1], [0, 1]]) {
        const p = [0, 0, 0];
        p[i] = up ? high[i] : low[i];
        p[j] = (up ? a : b) ? high[j] : low[j];
        p[k] = (up ? b : a) ? high[k] : low[k];
        const normal = [0, 0, 0];
        normal[i] = up ? 1 : -1;
        vertices.push(...p, ...normal, 0, 0, 0);
      }
      faces.push(n, indices.length, 6, side);
      indices.push(first, first + 1, first + 2, first, first + 2, first + 3);
    }
  });
  const map: MapData = {
    items,
    materials: ["a"],
    batches: [{ material: 0, start: 0, count: indices.length }],
    vertices: new Float32Array(vertices),
    indices: new Uint32Array(indices),
    faces: new Uint32Array(faces),
    edges: new Float32Array(),
  };
  return new World(map, { materials: { get: () => new THREE.MeshBasicMaterial() }, model: () => null, light: new Light() } as unknown as Assets);
}

const at = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
const look = (w: World, from: THREE.Vector3, to: THREE.Vector3) => w.pick(new THREE.Ray(from, to.clone().sub(from).normalize()));

describe("rooms next to each other", () => {
  const one = room([0, 0, 0], [256, 256, 160]).map(([low, high]) => ({ low, high }));
  it("share a wall when drawn close", () => {
    for (const x of [230, 256, 290]) expect(joinRooms(one, [x, 16, 0], [512, 256, 160])).toEqual({ low: [256, 16, 0], high: [512, 256, 160], overlaps: false });
    expect(joinRooms(one, [-300, 0, 0], [-20, 256, 160]).high).toEqual([0, 256, 160]);
    expect(joinRooms(one, [0, 240, 0], [256, 512, 160]).low).toEqual([0, 256, 0]);
  });
  it("stay where they are when far away or on another floor", () => {
    expect(joinRooms(one, [320, 0, 0], [512, 256, 160]).low).toEqual([320, 0, 0]);
    expect(joinRooms(one, [240, 0, 160], [512, 256, 320]).low).toEqual([240, 0, 160]);
  });
  it("say so when one is on top of the other", () => expect(joinRooms(one, [128, 0, 0], [512, 256, 160]).overlaps).toBe(true));
});

describe("two rooms", () => {
  let w: World;
  beforeAll(() => {
    w = world([...room([0, 0, 0], [256, 256, 160]), ...room([256, 0, 0], [512, 256, 160])]);
  });

  it("knows inside from outside", () => {
    expect(w.isInside(at(128, 128, 80))).toBe(true);
    expect(w.isInside(at(400, 30, 20))).toBe(true);
    for (const p of [at(128, 128, 170), at(128, -10, 80), at(600, 128, 80), at(128, 128, -5)]) expect(w.isInside(p)).toBe(false);
    expect(w.isSolid(at(250, 128, 80))).toBe(true);
    expect(w.isSolid(at(128, 128, 80))).toBe(false);
  });

  it("looks past the ceiling, but not through the floor or the wall between", () => {
    const [sky, floor] = [at(128, 100, 600), at(128, 128, 16)];
    expect(look(w, sky, floor)!.point.z).toBeCloseTo(160);
    w.lookInside(true);
    expect(look(w, sky, floor)!.point.z).toBeCloseTo(16);
    expect(look(w, at(-300, 128, 80), at(0, 128, 80))!.point.x).toBeCloseTo(240);
    expect(look(w, at(128, 128, 80), at(128, 128, 0))!.point.z).toBeCloseTo(16);
    // The top of a wall touches the ceiling, so clicks go past it.
    expect(look(w, at(300, 128, 600), at(248, 128, 160))!.point.z).toBeCloseTo(16);
    w.lookInside(false);
    expect(look(w, sky, floor)!.point.z).toBeCloseTo(160);
  });

  it("still finds things a preview hides", () => {
    w.hide([5]);
    expect(look(w, at(128, 100, 600), at(128, 128, 16))!.point.z).toBeCloseTo(160);
    w.hide([]);
  });

  const point = (from: THREE.Vector3, to: THREE.Vector3, kind: "door" | "window" = "door") => openingAt(w, look(w, from, to)!, kind, 16);
  const span = (p: { corners: THREE.Vector3[] }, i: number) => {
    const all = p.corners.map((c) => c.getComponent(i));
    return [Math.min(...all), Math.max(...all)].map((n) => Math.round(n));
  };

  it("stands a doorway on the floor between the rooms", () => {
    const p = point(at(128, 128, 80), at(240, 131, 100));
    expect(p.problem).toBeUndefined();
    expect(p.outside).toBe(false);
    expect([span(p, 0), span(p, 1), span(p, 2)]).toEqual([[240, 240], [96, 160], [16, 128]]);
  });
  it("keeps it out of the corner", () => expect(span(point(at(128, 128, 80), at(240, 18, 60)), 1)).toEqual([16, 80]));
  it("puts a window at eye height", () => expect(span(point(at(128, 128, 80), at(240, 128, 20), "window"), 2)).toEqual([56, 104]));
  it("warns when it leads outside", () => expect(point(at(128, 128, 80), at(128, 16, 80)).outside).toBe(true));
  it("finds the wall when you point at the floor beside it", () => {
    const p = point(at(128, 128, 80), at(200, 130, 16));
    expect([span(p, 0), span(p, 2)]).toEqual([[240, 240], [16, 128]]);
    expect(w.map.items[p.hit!.item].key).toBe(1);
  });
  it("only goes in walls", () => expect(point(at(128, 128, 80), at(128, 128, 16)).problem).toBeTruthy());
  it("hangs a light under the ceiling", () => expect(hang(w, at(128, 128, 17)).z).toBeCloseTo(120));
});
