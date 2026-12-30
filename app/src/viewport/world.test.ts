import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { distanceToLine, placement } from "./world";

const move = (angles: [number, number, number], p: [number, number, number]) =>
  new THREE.Vector3(...p)
    .applyMatrix4(placement({ origin: [10, 0, 0], angles, scale: 2 }))
    .toArray()
    .map((n) => Math.round(n) + 0);

describe("placing props the way Source does", () => {
  it("yaw turns left", () => expect(move([0, 90, 0], [1, 0, 0])).toEqual([10, 2, 0]));
  it("pitch looks down", () => expect(move([90, 0, 0], [1, 0, 0])).toEqual([10, 0, -2]));
  it("roll leans right", () => expect(move([0, 0, 90], [0, 1, 0])).toEqual([10, 0, 2]));
  it("rolls first and yaws last", () => expect(move([0, 90, 90], [0, 1, 0])).toEqual([10, 0, 2]));
});

it("measures to the nearest part of a line", () => {
  expect(distanceToLine(5, 3, 0, 0, 10, 0)).toBe(3);
  expect(distanceToLine(13, 4, 0, 0, 10, 0)).toBe(5);
  expect(distanceToLine(3, 4, 0, 0, 0, 0)).toBe(5);
});
