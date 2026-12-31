import * as THREE from "three";
import { expect, it } from "vitest";
import { choices, fitTo, pixels, shapeOf, type Part, type Sheet } from "./parts";

const part = (name: string, x: number, y: number, w: number, h: number): Part => ({ name, start: [x, y], size: [w, h] });
const sheet: Sheet = {
  material: "a",
  size: [512, 512],
  from: "brushwork",
  image: "",
  whole: part("All of it", 0, 0, 512, 512),
  parts: [part("Window", 42, 88, 173, 302), part("Vent", 0, 0, 100, 50), part("Base", 0, 415, 512, 97)],
};
const names = (shape: [number, number]) => choices(sheet, shape).map((p) => p.name);

it("puts the part with the best shape first, and the whole texture last", () => {
  expect(names([96, 168])).toEqual(["Window", "Vent", "Base", "All of it"]);
  expect(names([128, 64])[0]).toBe("Vent");
  expect(names([1024, 32])[0]).toBe("Base");
  expect(names([0, 0])).toHaveLength(4);
});

it("repeats a strip along a long wall instead of stretching it", () => {
  const [, , base] = sheet.parts;
  expect(pixels(base, sheet, [1056, 50])).toEqual([2048, 97]);
  expect(pixels(base, sheet, [10, 50])).toEqual([512, 97]);
  expect(pixels(sheet.whole, sheet, [1000, 10])).toEqual([512, 512]);
  expect(pixels(sheet.parts[0], sheet, [1000, 10])).toEqual([173, 302]);
});

it("mirrors from the other edge", () => {
  const face = { key: 1, side: 2 };
  expect(fitTo([face], sheet.parts[0], sheet, [96, 168], false)).toMatchObject({ start: [42, 88], size: [173, 302] });
  expect(fitTo([face], sheet.parts[0], sheet, [96, 168], true)).toMatchObject({ start: [215, 88], size: [-173, 302] });
});

it("measures a side the way its texture lies", () => {
  const p = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);
  const wall = [p(0, 5, 0), p(96, 5, 0), p(96, 5, 168), p(0, 5, 168)];
  expect(shapeOf(wall, p(0, -1, 0))).toEqual([96, 168]);
  expect(shapeOf([p(5, 0, 0), p(5, 40, 0), p(5, 40, 9)], p(1, 0, 0))).toEqual([40, 9]);
  expect(shapeOf([p(0, 0, 1), p(30, 0, 1), p(30, 20, 1)], p(0, 0, 1))).toEqual([30, 20]);
});
