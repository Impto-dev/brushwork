// How a prop stands on a floor, hangs on a wall or lies on a slope, and where the prop brush puts them.
import * as THREE from "three";
import type { Vec3 } from "../map";
import type { Hit, World } from "./world";

/** The box around a model, seen from its own origin. */
export interface Box {
  low: Vec3;
  high: Vec3;
}

export interface PropPlacing {
  /** Where a new prop goes: on whatever you point at, or always on the floor. */
  on: "point" | "floor";
  /** Turns its back to walls and stands against them. */
  walls: boolean;
  lean: boolean;
  /** Turns each one a bit differently. */
  vary: boolean;
}

export const PLACING: PropPlacing = { on: "point", walls: true, lean: false, vary: false };

export interface Stance {
  origin: THREE.Vector3;
  angles: Vec3;
  /** Nothing when it just stands on the floor. */
  label: string;
  /** Its back is to a wall, so it turns in quarters. */
  against: boolean;
  /** From a prop on a wall down to the floor. */
  drop?: [THREE.Vector3, THREE.Vector3];
}

const UP = new THREE.Vector3(0, 0, 1);
const DOWN = new THREE.Vector3(0, 0, -1);
const SIDES = [new THREE.Vector3(1, 0, 0), new THREE.Vector3(-1, 0, 0), new THREE.Vector3(0, 1, 0), new THREE.Vector3(0, -1, 0)];
/** A prop goes against a wall when there is less room than this behind it. */
const NEAR = 12;

type Caster = Pick<World, "cast">;
type Surface = { point: THREE.Vector3; normal: THREE.Vector3; hit: Hit | null };

const around = (axis: THREE.Vector3, degrees: number) => new THREE.Quaternion().setFromAxisAngle(axis, THREE.MathUtils.degToRad(degrees));
const yawOf = (n: THREE.Vector3) => THREE.MathUtils.radToDeg(Math.atan2(n.y, n.x));
const corners = ({ low, high }: Box) => Array.from({ length: 8 }, (_, i) => new THREE.Vector3(...([0, 1, 2].map((n) => (i & (1 << n) ? high : low)[n]) as Vec3)));
const sizeOf = ({ low, high }: Box) => [0, 1, 2].map((i) => high[i] - low[i]) as Vec3;

/** Pitch, yaw and roll as the game writes them. */
export function anglesOf(turn: THREE.Quaternion): Vec3 {
  const e = new THREE.Euler().setFromQuaternion(turn, "ZYX");
  return [e.y, e.z, e.x].map((n) => {
    const degrees = Math.round(THREE.MathUtils.radToDeg(n) * 1000) / 1000;
    return ((degrees % 360) + 360) % 360;
  }) as Vec3;
}

/** Most props face X. Something thin the other way, such as a sign, faces Y. */
const front = ([x, y]: Vec3) => (x > 2.2 * y ? -90 : 0);
/** Lies flat, such as a plate or a poster on the floor. On a wall its top faces the room. */
const isFlat = ([x, y, z]: Vec3) => z < 0.4 * Math.min(x, y);

/** `turned` is how far you turned it yourself, on the floor and against walls. */
export function stand(world: Caster, box: Box, surface: Surface, how: PropPlacing, turned: { free: number; wall: number }): Stance {
  const all = corners(box);
  const size = sizeOf(box);
  const reach = (turn: THREE.Quaternion, n: THREE.Vector3) => Math.min(...all.map((c) => c.clone().applyQuaternion(turn).dot(n)));
  const below = (p: THREE.Vector3) => world.cast(p, DOWN);
  let { point, normal } = surface;
  const onProp = surface.hit?.side === -1;
  let wall: { point: THREE.Vector3; normal: THREE.Vector3 } | null = null;
  let label = "";

  if (normal.z < -0.7) {
    if (how.on === "point") {
      const turn = around(UP, turned.free);
      return { origin: point.clone().addScaledVector(DOWN, -reach(turn, DOWN)), angles: anglesOf(turn), label: "Against the ceiling", against: false };
    }
    const floor = below(point.clone().add(DOWN));
    if (floor) ({ point, normal } = floor);
  } else if (normal.z <= 0.7) {
    const floor = below(point.clone().add(normal));
    const isWall = !onProp && Math.abs(normal.z) < 0.3;
    const level = new THREE.Vector3(normal.x, normal.y, 0).normalize();
    const fits = floor && point.z - floor.point.z < size[2];
    if (how.on === "point" && !onProp && !fits) {
      const flat = isFlat(size);
      const turn = around(UP, yawOf(normal)).multiply(flat ? around(new THREE.Vector3(0, 1, 0), 90).multiply(around(UP, 90 + turned.wall)) : around(UP, front(size) + turned.wall));
      const middle = new THREE.Vector3(...([0, 1, 2].map((i) => (box.low[i] + box.high[i]) / 2) as Vec3)).applyQuaternion(turn);
      const origin = point.clone().sub(middle);
      origin.addScaledVector(normal, point.clone().sub(origin).dot(normal) - reach(turn, normal));
      const centre = origin.clone().add(middle);
      const drop: Stance["drop"] = !floor ? undefined : [centre.clone().setZ(origin.z + reach(turn, UP)), new THREE.Vector3(centre.x, centre.y, floor.point.z)];
      return { origin, angles: anglesOf(turn), label: "On the wall, facing the room", against: true, drop };
    }
    if (floor) {
      if (isWall && how.walls) wall = { point, normal: level };
      ({ point, normal } = floor);
    }
  } else if (onProp) label = "On top of it";
  // The rounded top of a prop says little about how something lies on it.
  if (onProp || normal.z <= 0.7) normal = UP;

  const near = how.walls && !onProp ? walls(world, point, size[2]) : [];
  const deep = front(size) ? size[1] : size[0];
  wall ??= near.find((w) => w.far < deep / 2 + NEAR) ?? null;
  let turn = around(UP, wall ? yawOf(wall.normal) + front(size) + turned.wall : turned.free);
  if (how.lean && normal.z < 0.9999) turn = new THREE.Quaternion().setFromUnitVectors(UP, normal).multiply(turn);
  const origin = point.clone();
  if (wall) {
    origin.addScaledVector(wall.normal, wall.point.clone().sub(origin).dot(wall.normal) - reach(turn, wall.normal));
    label = "Back against the wall";
    // In a corner it stays out of the other wall too.
    for (const w of near) {
      const into = w.point.clone().sub(origin).dot(w.normal) - reach(turn, w.normal);
      if (into > 0) origin.addScaledVector(w.normal, into);
    }
  }
  // As low as it goes without sinking in. On a slope that is up to one corner.
  const ground = (p: THREE.Vector3) => point.z - ((p.x - point.x) * normal.x + (p.y - point.y) * normal.y) / normal.z;
  origin.z = 0;
  origin.z = Math.max(...all.map((c) => c.clone().applyQuaternion(turn).add(origin)).map((p) => ground(p) - p.z));
  return { origin, angles: anglesOf(turn), label, against: !!wall };
}

/** Walls around a spot on the floor, the nearest first. */
function walls(world: Caster, point: THREE.Vector3, tall: number) {
  const from = point.clone().setZ(point.z + Math.min(8, Math.max(1, tall / 2)));
  const found = SIDES.flatMap((way) => {
    const hit = world.cast(from, way);
    if (!hit || Math.abs(hit.normal.z) > 0.3) return [];
    const normal = hit.normal.clone().setZ(0).normalize();
    return [{ point: hit.point, normal, far: from.clone().sub(hit.point).dot(normal) }];
  });
  return found.sort((a, b) => a.far - b.far);
}

// The brush

/** A prop to paint with. `share` is how often it comes up next to the others. */
export interface Painted {
  model: string;
  share: number;
  class: string;
  box: Box;
}

export interface Brush {
  mix: Painted[];
  size: number;
  /** Room between props. */
  gap: number;
  turn: boolean;
  lean: boolean;
  /** Stays on the surface where you started. */
  same: boolean;
}

export const BRUSH: Brush = { mix: [], size: 128, gap: 30, turn: true, lean: true, same: true };
export const SIZES = [16, 1024] as const;
/** More in one stroke would only slow everything down. */
export const MOST_PAINTED = 400;

export interface Spread {
  model: Painted;
  origin: THREE.Vector3;
  angles: Vec3;
  point: THREE.Vector3;
  radius: number;
}

/** Room a prop takes on the ground. */
const radiusOf = (size: Vec3) => Math.min(size[0], size[1]) / 2;
export const roomFor = (box: THREE.Box3): { point: THREE.Vector3; radius: number } => ({ point: box.getCenter(new THREE.Vector3()).setZ(box.min.z), radius: radiusOf(box.getSize(new THREE.Vector3()).toArray()) });

/** Picks a few free spots inside the circle. `taken` has what is there already. */
export function spread(world: Caster, brush: Brush, start: Hit, now: Hit, taken: { point: THREE.Vector3; radius: number }[], random = Math.random): Spread[] {
  const out: Spread[] = [];
  const total = brush.mix.reduce((n, m) => n + m.share, 0);
  if (!(total > 0)) return out;
  const { normal } = now;
  const side = new THREE.Vector3().crossVectors(Math.abs(normal.z) > 0.9 ? new THREE.Vector3(1, 0, 0) : UP, normal).normalize();
  const other = new THREE.Vector3().crossVectors(normal, side);
  const radius = brush.size / 2;
  for (let i = 0; i < 24; i++) {
    let left = random() * total;
    const model = brush.mix.find((m) => (left -= m.share) < 0) ?? brush.mix[brush.mix.length - 1];
    const [angle, far] = [random() * Math.PI * 2, Math.sqrt(random()) * radius];
    const over = now.point.clone().addScaledVector(side, Math.cos(angle) * far).addScaledVector(other, Math.sin(angle) * far).addScaledVector(normal, Math.min(32, radius));
    const hit = world.cast(over, normal.clone().negate());
    if (!hit || hit.distance > Math.min(32, radius) + radius) continue;
    const level = hit.normal.dot(start.normal) > 0.999 && Math.abs(hit.point.clone().sub(start.point).dot(start.normal)) < 0.5;
    if (brush.same && hit.item !== start.item && !level) continue;
    if (brush.same && hit.item === start.item && hit.side !== start.side && hit.normal.dot(start.normal) < 0.3) continue;
    if (!brush.lean && hit.normal.z < 0.3) continue;
    const size = sizeOf(model.box);
    const room = radiusOf(size);
    if ([...taken, ...out].some((t) => t.point.distanceTo(hit.point) < t.radius + room + brush.gap)) continue;
    const free = brush.turn ? random() * 360 : 0;
    const { origin, angles } = lie(model.box, hit, brush.lean, free);
    // Not on the other side of a wall.
    const eye = now.point.clone().addScaledVector(normal, 2);
    const way = hit.point.clone().addScaledVector(hit.normal, 2).sub(eye);
    if (way.length() > 0.1 && (world.cast(eye, way.clone().normalize())?.distance ?? Infinity) < way.length()) continue;
    // Nor halfway in one.
    const from = hit.point.clone().addScaledVector(hit.normal, Math.min(4, Math.max(1, size[2] / 2)));
    const blocked = [side, other].some((way) => [1, -1].some((s) => (world.cast(from, way.clone().multiplyScalar(s))?.distance ?? Infinity) < room));
    if (!blocked) out.push({ model, origin, angles, point: hit.point, radius: room });
  }
  return out;
}

function lie(box: Box, { point, normal }: Hit, lean: boolean, free: number): { origin: THREE.Vector3; angles: Vec3 } {
  if (!lean || normal.z > 0.9999) {
    const { origin, angles } = stand({ cast: () => null }, box, { point, normal, hit: null }, { on: "floor", walls: false, lean, vary: false }, { free, wall: 0 });
    return { origin, angles };
  }
  const turn = new THREE.Quaternion().setFromUnitVectors(UP, normal).multiply(around(UP, free));
  return { origin: point.clone().addScaledVector(normal, -box.low[2]), angles: anglesOf(turn) };
}
