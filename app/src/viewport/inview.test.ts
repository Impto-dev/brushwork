import * as THREE from "three";
import { expect, it } from "vitest";
import type { Assets } from "./assets";
import { ballsOf, seesAny, viewOf } from "./inview";
import { Light } from "./light";
import { mapOf } from "./testmap";
import { World } from "./world";

const box = (x: number, y: number, z: number, size = 64) => new THREE.Box3(new THREE.Vector3(x, y, z), new THREE.Vector3(x + size, y + size, z + size));

/** Each block has its own material. */
function worldOf(boxes: THREE.Box3[]) {
  const map = mapOf(boxes);
  Object.assign(map, { materials: boxes.map((_, i) => `m${i}`), batches: boxes.map((_, i) => ({ material: i, start: i * 36, count: 36 })) });
  const assets = { materials: { get: () => new THREE.MeshBasicMaterial() }, model: () => null, light: new Light() } as unknown as Assets;
  const world = new World(map, assets);
  const mesh = world.solid.children[0] as THREE.Mesh;
  return { map, world, drawn: () => mesh.geometry.groups.map((g) => g.materialIndex!) };
}

function eye(from: [number, number, number], to: [number, number, number]) {
  const camera = new THREE.PerspectiveCamera(70, 2, 4, 130000);
  camera.up.set(0, 0, 1);
  camera.position.set(...from);
  camera.lookAt(...to);
  camera.updateProjectionMatrix();
  return camera;
}

const row = Array.from({ length: 40 }, (_, i) => box((i - 20) * 2000, 0, 0));

it("leaves out what is behind you", () => {
  const { world, drawn } = worldOf(row);
  world.look(viewOf(eye([0, 32, 32], [1000, 32, 32])));
  expect(Math.min(...drawn())).toBeGreaterThanOrEqual(20);
  expect(drawn()).toContain(39);
  world.look(viewOf(eye([-100, 32, 32], [-1000, 32, 32])));
  expect(Math.max(...drawn())).toBeLessThan(20);
});

it("still finds what is behind you", () => {
  const { world } = worldOf(row);
  world.look(viewOf(eye([-100, 32, 32], [-1000, 32, 32])));
  expect(world.pick(new THREE.Ray(new THREE.Vector3(1000, 32, 32), new THREE.Vector3(1, 0, 0)))?.item).toBe(21);
});

it("draws everything while doors are somewhere else", () => {
  const { map, world, drawn } = worldOf(row);
  const view = viewOf(eye([-100, 32, 32], [-1000, 32, 32]));
  world.look(view);
  world.tryOut(new Map([[map.items[30].key, new THREE.Matrix4().makeTranslation(-30000, 0, 0)]]));
  world.look(view);
  expect(drawn()).toHaveLength(40);
  world.tryOut(new Map());
  world.look(view);
  expect(drawn()).not.toContain(30);
});

it("never leaves out something you can see", () => {
  let seed = 7;
  const random = () => (seed = (seed * 16807) % 2147483647) / 2147483647;
  const spot = (reach: number): [number, number, number] => [0, 1, 2].map(() => (random() - 0.5) * reach) as [number, number, number];
  // Some are much bigger than a cell.
  const { map, world, drawn } = worldOf(Array.from({ length: 120 }, (_, i) => box(...spot(12000), i % 10 ? 100 : 5000)));
  const p = new THREE.Vector3();
  for (let n = 0; n < 60; n++) {
    const view = viewOf(eye(spot(12000), spot(12000)));
    world.look(view);
    const shown = new Set(drawn());
    for (let i = 0; i < map.indices.length; i++) if (view.containsPoint(p.fromArray(map.vertices, map.indices[i] * 9))) expect(shown.has(Math.floor(i / 36))).toBe(true);
  }
});

it("draws a kind of prop when one of them is in view", () => {
  const mesh = new THREE.InstancedMesh(new THREE.BoxGeometry(20, 20, 20), new THREE.MeshBasicMaterial(), 2);
  mesh.geometry.computeBoundingBox();
  const put = (x: number, size: number) => mesh.setMatrixAt(1, new THREE.Matrix4().makeTranslation(x, 0, 0).scale(new THREE.Vector3(size, size, size)));
  const view = viewOf(eye([0, 0, 0], [100, 0, 0]));
  mesh.setMatrixAt(0, new THREE.Matrix4().makeTranslation(-500, 0, 0));
  put(500, 1);
  expect(seesAny(view, ballsOf(mesh))).toBe(true);
  put(-200, 1);
  expect(seesAny(view, ballsOf(mesh))).toBe(false);
  // Big enough to reach past you.
  put(-200, 30);
  expect(seesAny(view, ballsOf(mesh))).toBe(true);
  // Hidden ones have no size.
  put(500, 0);
  expect(seesAny(view, ballsOf(mesh))).toBe(false);
});
