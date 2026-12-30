import * as THREE from "three";
import type { Vec3 } from "../map";

export const snapTo = (n: number, grid: number) => (grid > 0 ? Math.round(n / grid) * grid : n);

export const AXIS = [new THREE.Vector3(1, 0, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, 0, 1)] as const;

export const vec = (v: THREE.Vector3): Vec3 => [tidy(v.x), tidy(v.y), tidy(v.z)];
/** Drops rounding noise far below what a map can use. */
export const tidy = (n: number) => Math.round(n * 1e6) / 1e6 + 0;

/** How far along a line the ray passes closest. Nothing when you look straight down the line. */
export function alongLine(ray: THREE.Ray, from: THREE.Vector3, way: THREE.Vector3): number | null {
  const b = ray.direction.dot(way);
  const d = 1 - b * b;
  if (d < 1e-4) return null;
  const w = from.clone().sub(ray.origin);
  return (b * ray.direction.dot(w) - way.dot(w)) / d;
}

export function onPlane(ray: THREE.Ray, point: THREE.Vector3, normal: THREE.Vector3): THREE.Vector3 | null {
  const speed = ray.direction.dot(normal);
  if (Math.abs(speed) < 1e-4) return null;
  const t = point.clone().sub(ray.origin).dot(normal) / speed;
  return t > 0 && t < 1e6 ? ray.at(t, new THREE.Vector3()) : null;
}

/** The axis a direction is closest to. */
export function mainAxis(n: THREE.Vector3): number {
  const size = [Math.abs(n.x), Math.abs(n.y), Math.abs(n.z)];
  // On a tie the later axis wins, so slopes count as floors.
  return size[2] >= size[0] - 1e-6 && size[2] >= size[1] - 1e-6 ? 2 : size[1] >= size[0] - 1e-6 ? 1 : 0;
}

/** Snaps two directions to the grid and works out the third, so the point stays on the surface. */
export function snapOn(p: THREE.Vector3, on: THREE.Vector3, normal: THREE.Vector3, grid: number): THREE.Vector3 {
  const main = mainAxis(normal);
  const out = p.clone();
  for (let i = 0; i < 3; i++) if (i !== main) out.setComponent(i, snapTo(p.getComponent(i), grid));
  return onto(out, on, normal, main);
}

/** Moves a point along one axis until it lies on the surface. */
export function onto(p: THREE.Vector3, on: THREE.Vector3, normal: THREE.Vector3, main: number): THREE.Vector3 {
  const off = on.clone().sub(p).dot(normal) / normal.getComponent(main);
  return p.clone().setComponent(main, p.getComponent(main) + off);
}

/** The rectangle between two points on a surface. */
export function rectangle(a: THREE.Vector3, b: THREE.Vector3, normal: THREE.Vector3): THREE.Vector3[] {
  const main = mainAxis(normal);
  const [i, j] = [0, 1, 2].filter((n) => n !== main);
  const mixed = (from: THREE.Vector3, axis: number, to: THREE.Vector3) => onto(from.clone().setComponent(axis, to.getComponent(axis)), a, normal, main);
  return [a.clone(), mixed(a, i, b), mixed(mixed(a, i, b), j, b), mixed(a, j, b)];
}

/** Three rows of four, as commands want them. */
export function rows(m: THREE.Matrix4): number[] {
  const e = m.elements;
  return [0, 1, 2].flatMap((r) => [e[r], e[r + 4], e[r + 8], e[r + 12]]).map((n) => (Math.abs(n) < 1e-12 ? 0 : n));
}

/** Something done to the map around a fixed point. */
export function about(pivot: THREE.Vector3, m: THREE.Matrix4): THREE.Matrix4 {
  return new THREE.Matrix4()
    .makeTranslation(pivot)
    .multiply(m)
    .multiply(new THREE.Matrix4().makeTranslation(pivot.clone().negate()));
}
