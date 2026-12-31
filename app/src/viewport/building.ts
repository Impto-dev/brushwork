// Finding the right place for rooms, doorways and lights, so you only have to point.
import * as THREE from "three";
import type { Vec3 } from "../map";
import { AXIS, snapTo } from "./geometry";
import type { Hit, World } from "./world";

/** Outer walls of rooms, floors and ceilings are this thick. */
export const WALL = 16;
/** Rooms drawn this close to another one share a wall with it. */
const MAGNET = 40;
const THICKEST = 128;
/** How far from a wall you can point and still mean that wall. */
const BESIDE = 72;

type Box = { low: Vec3; high: Vec3 };

/** Moves the sides of a new room against the rooms next to it, so there is no gap and no overlap. */
export function joinRooms(boxes: Box[], low: Vec3, high: Vec3): Box & { overlaps: boolean } {
  const shared = (b: Box, i: number) => Math.min(b.high[i], high[i]) - Math.max(b.low[i], low[i]);
  const out: Box = { low: [...low], high: [...high] };
  for (const i of [0, 1]) {
    const beside = boxes.filter((b) => shared(b, 2) > 1 && shared(b, 1 - i) > MAGNET);
    const close = (ends: number[], to: number) => ends.filter((n) => Math.abs(n - to) <= MAGNET);
    // The outermost end counts, because a room has walls inside its outline too.
    const [before, after] = [close(beside.map((b) => b.high[i]), low[i]), close(beside.map((b) => b.low[i]), high[i])];
    if (before.length) out.low[i] = Math.max(...before);
    if (after.length) out.high[i] = Math.min(...after);
  }
  const over = (b: Box) => [0, 1, 2].every((i) => Math.min(b.high[i], out.high[i]) - Math.max(b.low[i], out.low[i]) > 1);
  return { ...out, overlaps: boxes.some(over) };
}

export type Opening = "door" | "window";
const SIZES: Record<Opening, { wide: number; tall: number; up: number }> = {
  door: { wide: 64, tall: 112, up: 0 },
  window: { wide: 64, tall: 48, up: 40 },
};

export interface Place {
  corners: THREE.Vector3[];
  /** The wall it goes in. */
  hit?: Hit;
  /** Why it can't go here. */
  problem?: string;
  /** It can go here, but it makes a hole to the outside. */
  outside?: boolean;
}

/** Where a doorway or window goes when you point at a wall. Doorways stand on the floor. */
export function openingAt(world: World, hit: Hit, kind: Opening, grid: number): Place {
  if (hit.normal.z > 0.7) {
    // From above, a wall is a thin line. Pointing at the floor beside it is close enough.
    const off = hit.point.clone().setZ(hit.point.z + 56);
    const near = [1, -1].flatMap((way) => [0, 1].map((i) => world.cast(off, AXIS[i].clone().multiplyScalar(way)))).filter((h) => h !== null && h.distance <= BESIDE);
    if (near.length) hit = near.reduce((a, b) => (b!.distance < a!.distance ? b : a))!;
  }
  const { point, normal } = hit;
  if (hit.side < 0 || Math.abs(normal.z) > 0.1) return { corners: [], problem: "Point at a wall" };
  const size = SIZES[kind];
  const outline = world.outline({ key: world.map.items[hit.item].key, side: hit.side });
  const along = AXIS[2].clone().cross(normal).normalize();
  const off = point.clone().add(normal);
  const reach = (way: THREE.Vector3) => {
    const far = Math.max(...outline.map((p) => p.clone().sub(point).dot(way)));
    return Math.min(far, world.cast(off, way)?.distance ?? Infinity);
  };
  const [left, right] = [-reach(along.clone().negate()), reach(along)];
  if (right - left < size.wide) return { corners: [], problem: "This wall is too narrow" };
  const floor = world.cast(off, AXIS[2].clone().negate())?.point.z;
  const [low, high] = [point.z - reach(AXIS[2].clone().negate()), point.z + reach(AXIS[2])];
  const bottom = (floor ?? low) + size.up;
  const top = Math.min(bottom + size.tall, high);
  if (bottom < low - 0.1 || top - bottom < Math.min(size.tall, 72)) return { corners: [], problem: "It does not fit here" };
  const now = point.dot(along);
  const middle = THREE.MathUtils.clamp(snapTo(now, grid) - now, left + size.wide / 2, right - size.wide / 2);
  const at = (u: number, z: number) => point.clone().addScaledVector(along, middle + u).setZ(z);
  const half = size.wide / 2;
  const corners = [at(-half, bottom), at(half, bottom), at(half, top), at(-half, top)];

  // Go through the wall in three places and see where you come out.
  let outside = false;
  for (const u of [-half + 2, 0, half - 2]) {
    const start = at(u, (bottom + top) / 2);
    let deep = 1;
    const p = new THREE.Vector3();
    while (deep <= THICKEST + 1 && world.isSolid(p.copy(start).addScaledVector(normal, -deep))) deep += 4;
    if (deep > THICKEST + 1) return { corners, problem: "This wall is too thick" };
    outside ||= !world.isInside(p);
  }
  return { corners, hit, outside };
}

/** Just under the ceiling, or halfway up when the room is low. */
export function hang(world: World, from: THREE.Vector3): THREE.Vector3 {
  const above = world.cast(from, AXIS[2])?.distance;
  const below = world.cast(from, AXIS[2].clone().negate())?.distance ?? 0;
  if (above === undefined) return from.clone().setZ(from.z + 128);
  return from.clone().setZ(from.z + above - Math.min(24, (above + below) / 2));
}
