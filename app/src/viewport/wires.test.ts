import * as THREE from "three";
import { expect, test } from "vitest";
import { bow, counting } from "./wires";

test("a bow starts and ends at the things, and lines between the same two stay apart", () => {
  const [a, b] = [new THREE.Vector3(0, 0, 0), new THREE.Vector3(200, 0, 0)];
  const [one, two] = [bow(a, b), bow(a, b, 1)];
  expect(one[0].distanceTo(a)).toBeLessThan(1e-6);
  expect(one.at(-1)!.distanceTo(b)).toBeLessThan(1e-6);
  expect(two[9].z - one[9].z).toBeGreaterThan(20);
  const nth = counting();
  expect([nth({ from: 1, to: 2 }), nth({ from: 2, to: 1 }), nth({ from: 1, to: 3 })]).toEqual([0, 1, 0]);
});

test("something that sets off itself gets a loop", () => {
  const a = new THREE.Vector3(10, 20, 30);
  const loop = bow(a, a.clone());
  expect(loop[0].distanceTo(loop.at(-1)!)).toBeLessThan(1e-6);
  expect(Math.max(...loop.map((p) => p.z))).toBeGreaterThan(60);
});
