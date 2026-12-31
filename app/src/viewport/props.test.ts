import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { BRUSH, PLACING, spread, stand, type Box, type Brush } from "./props";
import { placement, type Hit, type World } from "./world";

const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
/** A room from -200 to 200 with its floor at 0 and ceiling at 128. */
const room = new THREE.Box3(v(-200, -200, 0), v(200, 200, 128));
const world = {
  cast: (from: THREE.Vector3, way: THREE.Vector3) => {
    let best: (Hit & { distance: number }) | null = null;
    for (let i = 0; i < 3; i++) {
      const w = way.getComponent(i);
      if (Math.abs(w) < 1e-6) continue;
      const distance = ((w > 0 ? room.max : room.min).getComponent(i) - from.getComponent(i)) / w;
      if (distance >= 0 && (!best || distance < best.distance)) best = { item: 0, side: i, point: from.clone().addScaledVector(way, distance), normal: v(0, 0, 0).setComponent(i, -Math.sign(w)), distance };
    }
    return best;
  },
} as Pick<World, "cast">;

const crate: Box = { low: [-20, -20, -20], high: [20, 20, 20] };
const cupboard: Box = { low: [-10, -24, 0], high: [10, 24, 80] };
const sign: Box = { low: [-30, -2, -10], high: [30, 2, 10] };
const plate: Box = { low: [-12, -12, 0], high: [12, 12, 3] };
const floor = (x: number, y: number) => ({ point: v(x, y, 0), normal: v(0, 0, 1), hit: { side: 0 } as Hit });
const wall = (y: number, z: number) => ({ point: v(200, y, z), normal: v(-1, 0, 0), hit: { side: 0 } as Hit });
const place = (box: Box, at: Parameters<typeof stand>[2], how = {}, turned = {}) => {
  const s = stand(world, box, at, { ...PLACING, ...how }, { free: 0, wall: 0, ...turned });
  const m = placement({ origin: s.origin.toArray(), angles: s.angles, scale: 1 });
  const all = new THREE.Box3(v(...box.low), v(...box.high)).applyMatrix4(m);
  const round = (p: THREE.Vector3) => p.toArray().map((n) => Math.round(n * 10) / 10 + 0);
  return { ...s, low: round(all.min), high: round(all.max) };
};

describe("a new prop", () => {
  it("stands on the floor", () => {
    expect(place(crate, floor(0, 0))).toMatchObject({ low: [-20, -20, 0], high: [20, 20, 40], label: "" });
    expect(place(crate, floor(0, 0), {}, { free: 90 }).angles).toEqual([0, 90, 0]);
  });
  it("turns its back to a wall that is near", () => {
    const s = place(cupboard, floor(195, 0));
    expect(s).toMatchObject({ low: [180, -24, 0], high: [200, 24, 80], angles: [0, 180, 0], against: true });
    expect(place(cupboard, floor(195, 0), { walls: false }).angles).toEqual([0, 0, 0]);
    expect(place(cupboard, floor(100, 0)).against).toBe(false);
  });
  it("stays out of both walls in a corner", () => expect(place(cupboard, floor(195, 190))).toMatchObject({ high: [200, 200, 80] }));
  it("stands below when you point low at a wall, and hangs when you point high", () => {
    expect(place(cupboard, wall(0, 40))).toMatchObject({ low: [180, -24, 0], label: "Back against the wall" });
    expect(place(sign, wall(0, 90))).toMatchObject({ low: [196, -30, 80], high: [200, 30, 100], label: "On the wall, facing the room" });
    expect(place(sign, wall(0, 90), { on: "floor" })).toMatchObject({ low: [196, -30, 0] });
  });
  it("shows the top of something flat to the room", () => {
    const s = place(plate, wall(10, 90));
    expect(s).toMatchObject({ low: [197, -2, 78], high: [200, 22, 102] });
    const up = v(0, 0, 1).transformDirection(placement({ origin: [0, 0, 0], angles: s.angles, scale: 1 }));
    expect(up.x).toBeCloseTo(-1);
  });
  it("touches the ceiling", () => expect(place(crate, { point: v(0, 0, 128), normal: v(0, 0, -1), hit: null })).toMatchObject({ high: [20, 20, 128] }));
  it("goes on top of a prop", () => {
    const top = { point: v(0, 0, 36), normal: v(0.3, 0, 0.95).normalize(), hit: { side: -1 } as Hit };
    expect(place(crate, top)).toMatchObject({ low: [-20, -20, 36], label: "On top of it", angles: [0, 0, 0] });
  });
  it("leans with a slope, or stands on its high side", () => {
    const slope = { point: v(0, 0, 0), normal: v(-1, 0, 2).normalize(), hit: null };
    const lean = place(crate, slope, { lean: true, walls: false });
    expect(lean.angles[0]).toBeCloseTo(360 - 26.565, 2);
    expect(place(crate, slope, { walls: false }).low).toEqual([-20, -20, 10]);
  });
});

describe("the prop brush", () => {
  const brush: Brush = { ...BRUSH, gap: 4, mix: [{ model: "a", share: 1, class: "prop_static", box: { low: [-4, -4, 0], high: [4, 4, 8] } }, { model: "b", share: 0, class: "prop_static", box: crate }] };
  const hit = (x: number): Hit => ({ item: 0, side: 2, point: v(x, 0, 0), normal: v(0, 0, 1) });
  let n = 1;
  const random = () => (n = (n * 16807) % 2147483647) / 2147483647;
  it("fills the circle without putting props in each other", () => {
    const all = spread(world, brush, hit(0), hit(0), [], random);
    expect(all.length).toBeGreaterThan(8);
    for (const a of all) {
      expect(a.model.model).toBe("a");
      expect(Math.hypot(a.origin.x, a.origin.y)).toBeLessThanOrEqual(64);
      expect(a.origin.z).toBeCloseTo(0);
      for (const b of all) if (a !== b) expect(a.point.distanceTo(b.point)).toBeGreaterThanOrEqual(12);
    }
    expect(spread(world, brush, hit(0), hit(0), [{ point: v(0, 0, 0), radius: 100 }], random)).toEqual([]);
  });
  it("stays out of walls and needs a prop", () => {
    for (const a of spread(world, brush, hit(190), hit(190), [], random)) expect(a.origin.x).toBeLessThanOrEqual(196);
    expect(spread(world, { ...brush, mix: [] }, hit(0), hit(0), [], random)).toEqual([]);
  });
});
