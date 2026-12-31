import * as THREE from "three";
import { expect, it } from "vitest";
import { readFall, stepsAt } from "./fall";

/** One prop at 100 0 50, that ends 40 lower and a quarter turned. */
function reply(): ArrayBuffer {
  const head = { keys: [7], moments: 2, lost: 0, heavy: 0, stays: ["prop_static"], pushed: [null] };
  let json = JSON.stringify(head);
  while (json.length % 4) json += " ";
  const half = Math.SQRT1_2;
  const poses = new Float32Array([100, 0, 50, 0, 0, 0, 1, 110, 0, 10, 0, 0, half, half]);
  const out = new Uint8Array(4 + json.length + poses.byteLength);
  new DataView(out.buffer).setUint32(0, json.length, true);
  out.set(new TextEncoder().encode(json), 4);
  out.set(new Uint8Array(poses.buffer), 4 + json.length);
  return out.buffer;
}

it("turns a fall into changes to the map", () => {
  const fall = readFall(reply(), [7], 0);
  const [step] = stepsAt(fall, 1, false);
  expect([step.key, step.class, step.matrix.length]).toEqual([7, "prop_static", 12]);
  const m = new THREE.Matrix4().set(...(step.matrix as [number, number, number, number, number, number, number, number, number, number, number, number]), 0, 0, 0, 1);
  const at = (x: number, y: number, z: number) => new THREE.Vector3(x, y, z).applyMatrix4(m).toArray().map((n) => Math.round(n * 100) / 100 + 0);
  expect(at(100, 0, 50)).toEqual([110, 0, 10]);
  expect(at(120, 0, 50)).toEqual([110, 20, 10]);
  expect(stepsAt(fall, 0, true)[0]).toMatchObject({ class: null });
  expect(stepsAt(fall, 0, true)[0].matrix.map((n) => Math.round(n * 1e4) / 1e4 + 0)).toEqual([1, 0, 0, 0, 0, 1, 0, 0, 0, 0, 1, 0]);
});
