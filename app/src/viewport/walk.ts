// Walking through the map on foot, about as in the game: walls stop you, you step up stairs, slide off
// steep ground, jump and duck. A player is a box that never turns, as in the game.
import * as THREE from "three";
import { ConvexHull } from "three/examples/jsm/math/ConvexHull.js";
import type { Item, MapData, Vec3 } from "../map";

/** Something you can't walk through. The inside is where every plane (three for the way, one for how far) is behind you. */
export interface Shape {
  low: Vec3;
  high: Vec3;
  planes: number[];
  ladder?: boolean;
}

const HALF = 16;
const TALL = 72;
const DUCKED = 36;
const EYE = 64;
const EYE_DUCKED = 28;
const STEP = 18;
const GRAVITY = 600;
const JUMP = 200;
const [WALK, RUN, CREEP, CLIMB] = [200, 400, 70, 150];
/** Ground steeper than this is no ground. About 45 degrees. */
const FLAT = 0.7;
/** The gap that always stays, so rounding never puts you in a wall. */
const GAP = 1 / 32;
const LAND_THICK = 16;

/** What the game lets you walk through. */
const OPEN = /^(trigger_|func_(illusionary|areaportal|viscluster|occluder|dustmotes|dustcloud|smokevolume|precipitation|ladder|buyzone|bomb_target|hostage_rescue|no|proprespawnzone|respawnroom$|fish_pool|instance|lod$)|env_|info_|light|logic_|momentary_rot_button$)/;
const OPEN_SIDES = /^tools\/tools(trigger|skip|hint|areaportal|occluder|npcclip|blocklight|block_los|fog|dotted)|(^|[/_])(water|slime)(?!fall|_?(damage|stain|tower|wall|pipe|tank))/;
const LADDER = /^tools\/toolsinvisibleladder/;

/** A shape from its sides. The box around it counts too: without that, a corner would stop you too early. */
export function shapeOf(points: Vec3[], sides: { normal: Vec3; point: Vec3 }[]): Shape | null {
  const low: Vec3 = [Infinity, Infinity, Infinity];
  const high: Vec3 = [-Infinity, -Infinity, -Infinity];
  for (const p of points)
    for (let i = 0; i < 3; i++) {
      low[i] = Math.min(low[i], p[i]);
      high[i] = Math.max(high[i], p[i]);
    }
  // Something that is gone, such as a broken window, has no size left.
  if (!(high[0] - low[0] > 1e-3 && high[1] - low[1] > 1e-3 && high[2] - low[2] > 1e-3)) return null;
  const planes: number[] = [];
  for (let i = 0; i < 3; i++)
    for (const way of [1, -1]) planes.push(...[0, 1, 2].map((k) => (k === i ? way : 0)), way > 0 ? high[i] : -low[i]);
  for (const { normal: n, point: p } of sides) {
    const long = Math.hypot(...n);
    if (long < 1e-9 || n.some((v) => Math.abs(v) > long * 0.99999)) continue;
    planes.push(n[0] / long, n[1] / long, n[2] / long, (n[0] * p[0] + n[1] * p[1] + n[2] * p[2]) / long);
  }
  return { low, high, planes };
}

/** A bit of terrain: a triangle with some ground under it. */
function groundOf(a: Vec3, b: Vec3, c: Vec3): Shape | null {
  const [u, v] = [b.map((n, i) => n - a[i]), c.map((n, i) => n - a[i])];
  const n: Vec3 = [u[1] * v[2] - u[2] * v[1], u[2] * v[0] - u[0] * v[2], u[0] * v[1] - u[1] * v[0]];
  const long = Math.hypot(...n);
  if (long < 1e-6) return null;
  const under = (p: Vec3): Vec3 => [0, 1, 2].map((i) => p[i] - (n[i] / long) * LAND_THICK) as Vec3;
  const sides = [{ normal: n, point: a }, { normal: n.map((k) => -k) as Vec3, point: under(a) }];
  for (const [p, q] of [[a, b], [b, c], [c, a]]) {
    const e = q.map((k, i) => k - p[i]);
    sides.push({ normal: [e[1] * n[2] - e[2] * n[1], e[2] * n[0] - e[0] * n[2], e[0] * n[1] - e[1] * n[0]], point: p });
  }
  return shapeOf([a, b, c, under(a), under(b), under(c)], sides);
}

/** The shapes of a brush as it is in `map` now, which can be somewhere else than where it started. */
function brushShapes(map: MapData, item: Item, faces: number[]): Shape[] {
  const { vertices, indices } = map;
  const at = (i: number) => [...vertices.subarray(indices[i] * 9, indices[i] * 9 + 3)] as Vec3;
  const names = item.materials.map((m) => map.materials[m] ?? "");
  const ladder = names.some((n) => LADDER.test(n));
  if (!ladder && names.some((n) => OPEN_SIDES.test(n))) return [];
  const out: (Shape | null)[] = [];
  const points: Vec3[] = [];
  const sides: { normal: Vec3; point: Vec3 }[] = [];
  for (const f of faces) {
    const [start, count, side] = [map.faces[f + 1], map.faces[f + 2], map.faces[f + 3]];
    if (item.land?.length) {
      // Of a brush with terrain only the terrain is left in the game.
      if (item.land.includes(side)) for (let i = start; i < start + count; i += 3) out.push(groundOf(at(i), at(i + 1), at(i + 2)));
      continue;
    }
    for (let i = start; i < start + count; i++) points.push(at(i));
    if (count) sides.push({ normal: [...vertices.subarray(indices[start] * 9 + 3, indices[start] * 9 + 6)] as Vec3, point: at(start) });
  }
  if (points.length) out.push(shapeOf(points, sides));
  return out.filter((s) => s !== null).map((s) => (ladder ? { ...s, ladder } : s));
}

/** The parts of a prop from its own collision model, put where it stands. */
export function propShapes(parts: Vec3[][], place: THREE.Matrix4): Shape[] {
  // Something that is gone has no size.
  if (Math.abs(place.determinant()) < 1e-9) return [];
  return parts.flatMap((part) => {
    const points = part.map((p) => new THREE.Vector3(...p).applyMatrix4(place));
    if (points.length < 4) return [];
    const hull = new ConvexHull().setFromPoints(points);
    const sides = hull.faces.map((f) => ({ normal: f.normal.toArray() as Vec3, point: f.edge.head().point.toArray() as Vec3 }));
    return shapeOf(points.map((p) => p.toArray() as Vec3), sides) ?? [];
  });
}

/** Where the map knows its things to be right now. */
export interface Places {
  map: MapData;
  /** Places in `items` of what is not where it started. */
  moved(): Set<number>;
  placeOf(item: number): THREE.Matrix4;
}

/** Everything in a map that you can't walk through. */
export class Solids {
  /** For each thing its shapes. Those of props come when their files are read. */
  private shapes = new Map<number, Shape[]>();
  private faces = new Map<number, number[]>();
  private old = new Set<number>();
  /** Things nobody came near yet, with a box around them. A big map has thousands, so they only get a shape when it matters. */
  private later = new Map<number, { low: Vec3; high: Vec3 }>();

  constructor(
    private world: Places,
    private model: (path: string) => Vec3[][] | null,
  ) {
    const { items, faces } = world.map;
    const parents = new Map(items.map((i) => [i.key, i]));
    for (let f = 0; f < faces.length; f += 4) {
      const item = items[faces[f]];
      const owner = item.parent === null ? null : parents.get(item.parent);
      if (item.hidden || (owner && (owner.hidden || OPEN.test(owner.label.toLowerCase()))) || (owner && /^func_brush$/i.test(owner.label) && valueOf(owner, "solidity") === "1")) continue;
      const own = this.faces.get(faces[f]);
      if (own) own.push(f);
      else this.faces.set(faces[f], [f]);
    }
    for (const i of this.faces.keys()) {
      // Terrain can stick out of its brush.
      if (items[i].land?.length) this.make(i);
      else this.later.set(i, items[i]);
    }
    items.forEach((item, i) => isSolidProp(item) && this.ask(i));
  }

  /** A prop where it stands, once its file is read. */
  private ask(i: number) {
    const parts = this.model(this.world.map.items[i].model);
    if (!parts) return void this.old.add(i);
    let far = 0;
    for (const part of parts) for (const p of part) far = Math.max(far, Math.hypot(...p));
    const place = this.world.placeOf(i);
    const [x, y, z] = place.elements.slice(12);
    far = far * place.getMaxScaleOnAxis() + 1;
    this.shapes.delete(i);
    this.later.set(i, { low: [x - far, y - far, z - far], high: [x + far, y + far, z + far] });
  }

  private make(i: number) {
    this.later.delete(i);
    const item = this.world.map.items[i];
    const faces = this.faces.get(i);
    this.shapes.set(i, faces ? brushShapes(this.world.map, item, faces) : propShapes(this.model(item.model) ?? [], this.world.placeOf(i)));
  }

  /** Follows doors that move, and props that have arrived. */
  update() {
    const moved = this.world.moved();
    const again = new Set([...moved, ...this.old]);
    this.old = new Set(moved);
    for (const i of again) if (this.faces.has(i)) this.make(i);
    else if (isSolidProp(this.world.map.items[i])) this.ask(i);
  }

  /** What touches this box. */
  near(low: Vec3, high: Vec3): Shape[] {
    const touches = (s: { low: Vec3; high: Vec3 }) => s.low[0] <= high[0] && s.high[0] >= low[0] && s.low[1] <= high[1] && s.high[1] >= low[1] && s.low[2] <= high[2] && s.high[2] >= low[2];
    for (const [i, box] of this.later) if (touches(box)) this.make(i);
    const out: Shape[] = [];
    for (const list of this.shapes.values()) for (const s of list) if (touches(s)) out.push(s);
    return out;
  }
}

const valueOf = (item: Item, key: string) => item.values.find(([k]) => k.toLowerCase() === key)?.[1];
const isSolidProp = (item: Item) => !!item.model && !!item.origin && !item.hidden && /^prop_/i.test(item.label) && valueOf(item, "solid") !== "0";

export interface Hit {
  /** How much of the way is free, from 0 to 1. */
  part: number;
  normal: Vec3 | null;
}

/** Moves the box of a player, with its feet at `from`, and says what stops it. What it is in already does not count. */
export function trace(shapes: Shape[], from: Vec3, to: Vec3, tall: number): Hit {
  let best: Hit = { part: 1, normal: null };
  const by = to.map((n, i) => n - from[i]);
  for (const { planes, ladder } of shapes) {
    if (ladder) continue;
    let [enter, leave] = [-1, 1];
    let normal = -1;
    let out = false;
    for (let p = 0; p < planes.length; p += 4) {
      const [x, y, z] = [planes[p], planes[p + 1], planes[p + 2]];
      // How far the box reaches towards the plane, counted from the feet.
      const reach = HALF * (Math.abs(x) + Math.abs(y)) + (z < 0 ? -z * tall : 0);
      const start = x * from[0] + y * from[1] + z * from[2] - planes[p + 3] - reach;
      const end = start + x * by[0] + y * by[1] + z * by[2];
      if (start > 0) out = true;
      if (start > 0 && (end >= GAP || end >= start)) {
        enter = 2;
        break;
      }
      if (start <= 0 && end <= 0) continue;
      if (start > end) {
        const at = Math.max(0, (start - GAP) / (start - end));
        if (at > enter) [enter, normal] = [at, p];
      } else leave = Math.min(leave, (start + GAP) / (start - end));
    }
    if (out && enter < leave && enter > -1 && enter < best.part) best = { part: enter, normal: planes.slice(normal, normal + 3) as Vec3 };
  }
  return best;
}

const inside = (shapes: Shape[], feet: Vec3, tall: number) =>
  shapes.some(({ planes, ladder }) => {
    if (ladder) return false;
    for (let p = 0; p < planes.length; p += 4) {
      const [x, y, z] = [planes[p], planes[p + 1], planes[p + 2]];
      if (x * feet[0] + y * feet[1] + z * feet[2] - planes[p + 3] - HALF * (Math.abs(x) + Math.abs(y)) - (z < 0 ? -z * tall : 0) > -GAP) return false;
    }
    return true;
  });

/** What you want to do. Along the way you look, and to the right of it, from -1 to 1. */
export interface Wish {
  ahead: number;
  right: number;
  run: boolean;
  duck: boolean;
  jump: boolean;
}

export const REST: Wish = { ahead: 0, right: 0, run: false, duck: false, jump: false };

export class Walker {
  feet: Vec3 = [0, 0, 0];
  speed: Vec3 = [0, 0, 0];
  ducked = false;
  grounded = false;
  /** Still in the air of a jump. A held key jumps once. */
  private jumped = false;
  /** The eyes follow the feet with a short delay, so stairs are no jolts. */
  private lag = 0;
  private height = EYE;
  /** Where you last stood, for when you fall out of the map. */
  private safe: Vec3 | null = null;

  constructor(private solids: () => Solids) {}

  get tall() {
    return this.ducked ? DUCKED : TALL;
  }

  get eye(): Vec3 {
    return [this.feet[0], this.feet[1], this.feet[2] + this.height + this.lag];
  }

  get low(): Vec3 {
    return [this.feet[0] - HALF, this.feet[1] - HALF, this.feet[2]];
  }

  get high(): Vec3 {
    return [this.feet[0] + HALF, this.feet[1] + HALF, this.feet[2] + this.tall];
  }

  private around(by: Vec3, more = STEP * 2 + 4) {
    const [low, high] = [this.low, this.high];
    return this.solids().near(low.map((n, i) => n + Math.min(0, by[i]) - more) as Vec3, high.map((n, i) => n + Math.max(0, by[i]) + more) as Vec3);
  }

  /** Stands here if there is room, on the first ground within `drop`. Says whether it could. */
  stand(feet: Vec3, drop = 4096): boolean {
    const shapes = this.solids().near([feet[0] - HALF, feet[1] - HALF, feet[2] - drop - 1], [feet[0] + HALF, feet[1] + HALF, feet[2] + TALL]);
    if (inside(shapes, feet, TALL)) return false;
    const hit = trace(shapes, feet, [feet[0], feet[1], feet[2] - drop], TALL);
    if (!hit.normal) return false;
    this.feet = [feet[0], feet[1], feet[2] - drop * hit.part];
    this.safe = [...this.feet];
    Object.assign(this, { speed: [0, 0, 0], ducked: false, grounded: true, lag: 0, height: EYE });
    return true;
  }

  /** One moment later. Says whether anything still moves. */
  step(seconds: number, wish: Wish, yaw: number, pitch = 0): boolean {
    // Short steps, so a slow computer walks the same as a fast one.
    const times = Math.max(1, Math.ceil(seconds * 66));
    for (let i = 0; i < times; i++) this.tick(seconds / times, wish, yaw, pitch);
    const want = this.ducked ? EYE_DUCKED : EYE;
    this.lag *= Math.exp(-seconds * 14);
    if (Math.abs(this.lag) < 0.05) this.lag = 0;
    this.height += (want - this.height) * (1 - Math.exp(-seconds * 14));
    if (Math.abs(want - this.height) < 0.05) this.height = want;
    return !this.grounded || !!(this.lag || this.speed.some((v) => v) || this.height !== want || wish.ahead || wish.right || wish.duck !== this.ducked || wish.jump);
  }

  private tick(t: number, wish: Wish, yaw: number, pitch: number) {
    const reach = this.speed.map((v) => v * t) as Vec3;
    const shapes = this.around(reach);
    this.duck(wish.duck, shapes);
    this.lift(shapes);
    const [ahead, right] = [[Math.cos(yaw), Math.sin(yaw)], [Math.sin(yaw), -Math.cos(yaw)]];
    const way = [0, 1].map((i) => ahead[i] * wish.ahead + right[i] * wish.right);
    const long = Math.hypot(...way) || 1;
    const top = this.ducked ? CREEP : wish.run ? RUN : WALK;
    const want = way.map((n) => (n / long) * top);

    const ladder = shapes.find((s) => s.ladder && this.touches(s));
    if (ladder && !(wish.jump && !this.jumped)) {
      const up = wish.ahead * (pitch > -0.35 ? 1 : -1) * CLIMB;
      this.speed = [want[0] / 2, want[1] / 2, up];
      this.grounded = false;
      this.slide(shapes, t);
      if (up < 0) this.settle(shapes, 2);
      return;
    }

    if (this.grounded) this.settle(shapes, 2);
    if (this.grounded && wish.jump && !this.jumped) {
      this.speed[2] = JUMP;
      this.grounded = false;
      this.jumped = true;
    } else if (!wish.jump) this.jumped = false;
    // Quick to start and stop on the ground, slow to turn in the air.
    const pull = 1 - Math.exp(-t * (this.grounded ? 12 : 1.5));
    if (this.grounded || way.some((n) => n)) for (const i of [0, 1]) this.speed[i] += (want[i] - this.speed[i]) * pull;
    if (this.grounded && !way.some((n) => n) && Math.hypot(this.speed[0], this.speed[1]) < 4) this.speed = [0, 0, 0];
    if (!this.grounded) {
      this.speed[2] = Math.max(-3500, this.speed[2] - GRAVITY * t);
      this.slide(shapes, t);
      if (this.speed[2] <= 0) this.settle(shapes, 0.5);
    } else if (this.speed.some((v) => v)) this.stride(shapes, t);
    if (this.grounded) this.safe = [...this.feet];
    // Out of the map there is nothing to land on.
    else if (this.safe && this.feet[2] < this.safe[2] - 8192) {
      this.feet = [...this.safe];
      this.speed = [0, 0, 0];
    }
  }

  /** Something came up under your feet, such as a lift or a block you just made. */
  private lift(shapes: Shape[]) {
    if (!inside(shapes, this.feet, this.tall)) return;
    const up: Vec3 = [this.feet[0], this.feet[1], this.feet[2] + STEP];
    if (inside(shapes, up, this.tall)) return;
    this.feet = [up[0], up[1], up[2] - STEP * trace(shapes, up, this.feet, this.tall).part];
  }

  private touches({ low, high }: Shape) {
    const [a, b] = [this.low, this.high];
    return [0, 1, 2].every((i) => a[i] - 2 <= high[i] && b[i] + 2 >= low[i]);
  }

  private duck(on: boolean, shapes: Shape[]) {
    if (on === this.ducked) return;
    if (!on && inside(shapes, this.feet, TALL)) return;
    this.ducked = on;
  }

  /** Looks for ground just below, and stands on it. */
  private settle(shapes: Shape[], within: number) {
    const hit = trace(shapes, this.feet, [this.feet[0], this.feet[1], this.feet[2] - within], this.tall);
    this.grounded = !!hit.normal && hit.normal[2] >= FLAT;
    if (!this.grounded) return;
    this.feet[2] -= within * hit.part;
    this.speed[2] = 0;
  }

  /** Walks, and steps up when something low is in the way. Going down stairs the feet stay on them. */
  private stride(shapes: Shape[], t: number) {
    const [start, speed] = [[...this.feet] as Vec3, [...this.speed] as Vec3];
    this.slide(shapes, t);
    const low = { feet: [...this.feet] as Vec3, speed: [...this.speed] as Vec3 };
    const up = trace(shapes, start, [start[0], start[1], start[2] + STEP], this.tall).part * STEP;
    this.feet = [start[0], start[1], start[2] + up];
    this.speed = [...speed];
    this.slide(shapes, t);
    const down = trace(shapes, this.feet, [this.feet[0], this.feet[1], this.feet[2] - up], this.tall);
    this.feet[2] -= up * down.part;
    const far = (p: Vec3) => (p[0] - start[0]) ** 2 + (p[1] - start[1]) ** 2;
    if ((down.normal && down.normal[2] < FLAT) || far(low.feet) >= far(this.feet) - 1e-6) {
      this.feet = low.feet;
      this.speed = low.speed;
    }
    this.settle(shapes, STEP);
    const rose = this.feet[2] - start[2];
    // Slopes are smooth by themselves.
    if (Math.abs(rose) > 2) this.lag -= rose;
  }

  /** Moves along the speed and slides past what is in the way. */
  private slide(shapes: Shape[], t: number) {
    const first = [...this.speed] as Vec3;
    const walls: Vec3[] = [];
    let left = t;
    for (let i = 0; i < 4 && left > 0; i++) {
      const hit = trace(shapes, this.feet, this.feet.map((n, k) => n + this.speed[k] * left) as Vec3, this.tall);
      for (let k = 0; k < 3; k++) this.feet[k] += this.speed[k] * left * hit.part;
      if (!hit.normal) return;
      left *= 1 - hit.part;
      walls.push(hit.normal);
      // Along every wall so far. In a corner of two that is the line where they meet.
      let next: Vec3 | null = null;
      for (const w of walls) {
        const into = first[0] * w[0] + first[1] * w[1] + first[2] * w[2];
        const along = first.map((v, k) => v - w[k] * into) as Vec3;
        if (walls.every((o) => o === w || along[0] * o[0] + along[1] * o[1] + along[2] * o[2] > -1e-6)) next = along;
      }
      if (!next && walls.length === 2) {
        const [a, b] = walls;
        const line = [a[1] * b[2] - a[2] * b[1], a[2] * b[0] - a[0] * b[2], a[0] * b[1] - a[1] * b[0]];
        const long = Math.hypot(...line) || 1;
        const much = (first[0] * line[0] + first[1] * line[1] + first[2] * line[2]) / long ** 2;
        next = line.map((v) => v * much) as Vec3;
      }
      this.speed = next ?? [0, 0, 0];
      if (!next) return;
    }
  }
}
