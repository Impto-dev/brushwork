import { describe, expect, it } from "vitest";
import { brightnessName } from "../LookMenu";
import type { LightData, MapData } from "../map";
import { Light } from "./light";

const words = (whole: number[], floats: number[]) => [...whole, ...new Uint32Array(new Float32Array(floats).buffer)];
const light = (faces: number[], props: number[] = []): LightData => ({ lamps: 1, step: 16, size: [20, 10], sheet: new Uint32Array(200), faces: new Uint32Array(faces), props: new Uint32Array(props) });
const map = (points: number[][], indices: number[], side = 2) =>
  ({ items: [{ key: 7 }], faces: new Uint32Array([0, 0, indices.length, side]), indices: new Uint32Array(indices), vertices: new Float32Array(points.flatMap((p) => [...p, 0, 0, 1, 0, 0, 0])) }) as unknown as MapData;
const places = (l: LightData | null, m: MapData) => {
  const all = new Light();
  all.set(l);
  const out = new Float32Array((m.vertices.length / 9) * 2);
  all.places(m, out);
  return [...out].map((n) => Math.round(n * 1000) / 1000);
};

describe("finding the light of a point", () => {
  // A floor from 100,200 with 3 by 2 spots, at 4,5 in the sheet.
  const floor = words([7, 2, 2, 4, 5, 3, 2], [100, 200, 16]);
  const points = [[100, 200, 0], [132, 200, 0], [132, 216, 0]];
  it("goes by where it is on its side", () => expect(places(light(floor), map(points, [0, 1, 2]))).toEqual([0.225, 0.55, 0.325, 0.55, 0.325, 0.65]));
  it("stays on the light of its own side when that has grown", () => expect(places(light(floor), map([[0, 0, 0], [999, 999, 0], [132, 216, 0]], [0, 1, 2]))).toEqual([0.225, 0.55, 0.325, 0.65, 0.325, 0.65]));
  it("says so when there is none", () => {
    expect(places(light(floor), map(points, [0, 1, 2], 3))).toEqual([-1, -1, -1, -1, -1, -1]);
    expect(places(null, map(points, [0, 1, 2]))).toEqual([-1, -1, -1, -1, -1, -1]);
  });
  it("goes by row and column on terrain", () => {
    const grid = Array.from({ length: 9 }, (_, i) => [i, 0, 0]);
    const out = places(light(words([7, 2, 3, 0, 0, 5, 5], [0, 0, 2])), map(grid, [0, 4, 3, 8, 5, 1]));
    // The middle one is two spots right and two down.
    expect(out.slice(8, 10)).toEqual([0.125, 0.25]);
  });
});

it("knows which light belongs to a prop", () => {
  const all = new Light();
  all.set(light([], [...words([5], Array(18).fill(1)), ...words([9], Array(18).fill(1))]));
  expect([all.prop(9), all.prop(5), all.prop(1)]).toEqual([1, 0, -1]);
});

it("a map without lamps stays bright", () => {
  const all = new Light();
  all.show(true);
  expect(all.shown).toBe(false);
  all.set(light([]));
  all.show(true);
  expect(all.shown).toBe(true);
});

it("says brightness in words", () => expect([0, 1, -2, 0.5].map(brightnessName)).toEqual(["Same as game", "2× brighter", "4× darker", "1.4× brighter"]));
