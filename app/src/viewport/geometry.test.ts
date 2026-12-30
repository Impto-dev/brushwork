import * as THREE from "three";
import { describe, expect, it } from "vitest";
import { about, alongLine, AXIS, mainAxis, onPlane, rectangle, rows, snapOn, snapTo } from "./geometry";

const v = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z);

it("finds the nearest place on a line", () => {
  const ray = new THREE.Ray(v(5, -10, 3), v(0, 1, 0));
  expect(alongLine(ray, v(0, 0, 0), AXIS[0])).toBeCloseTo(5);
  expect(alongLine(ray, v(0, 0, 0), AXIS[2])).toBeCloseTo(3);
  expect(alongLine(ray, v(0, 0, 0), AXIS[1])).toBeNull();
});

it("hits a plane in front, not behind", () => {
  const ray = new THREE.Ray(v(0, 0, 10), v(0, 0, -1));
  expect(onPlane(ray, v(0, 0, 0), AXIS[2])!.toArray()).toEqual([0, 0, 0]);
  expect(onPlane(ray, v(0, 0, 20), AXIS[2])).toBeNull();
  expect(onPlane(ray, v(0, 0, 0), AXIS[0])).toBeNull();
});

describe("drawing on a slope", () => {
  const slope = v(1, 0, 1).normalize();
  const on = v(3, 0, 0);
  const level = (p: THREE.Vector3) => p.clone().sub(on).dot(slope);
  it("snaps and stays on it", () => {
    const p = snapOn(v(17, 30, -14), on, slope, 16);
    expect([p.x, p.y]).toEqual([16, 32]);
    expect(level(p)).toBeCloseTo(0);
  });
  it("makes a rectangle on it", () => {
    const a = snapOn(v(0, 0, 3), on, slope, 16);
    const b = snapOn(v(32, 48, -29), on, slope, 16);
    const all = rectangle(a, b, slope);
    all.forEach((p) => expect(level(p)).toBeCloseTo(0));
    expect(all.map((p) => [Math.round(p.x), Math.round(p.y)])).toEqual([[0, 0], [32, 0], [32, 48], [0, 48]]);
  });
});

it("picks the main axis, and treats even slopes as floors", () => {
  expect(mainAxis(v(-1, 0, 0))).toBe(0);
  expect(mainAxis(v(0.7, 0.1, 0.7))).toBe(2);
});

it("turns around a point", () => {
  const m = about(v(16, 0, 0), new THREE.Matrix4().makeRotationZ(Math.PI / 2));
  const r = rows(m);
  expect(r[0] * 32 + r[3]).toBeCloseTo(16);
  expect(r[4] * 32 + r[7]).toBeCloseTo(16);
  expect(snapTo(23, 16)).toBe(16);
  expect(snapTo(23.4, 0)).toBe(23.4);
});
