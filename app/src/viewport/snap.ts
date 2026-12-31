// Finding the corners, edges and middles things can click onto.
import * as THREE from "three";
import type { MapData } from "../map";

export type SpotKind = "corner" | "middle" | "origin";
/** What moving and drawing clicks onto. */
export interface SnapTo extends Record<SpotKind, boolean> {
  grid: boolean;
  edge: boolean;
  /** Degrees between the steps of a turn. */
  turn: number;
}

/** As it starts in Advanced. */
export const SNAP: SnapTo = { grid: true, corner: true, edge: false, middle: false, origin: false, turn: 15 };
/** Beginner has no menu for it, so it always finds what is near. */
export const EASY_SNAP: SnapTo = { ...SNAP, edge: true };
export const TURNS = [1, 5, 15, 30, 45, 90];

const KINDS: SpotKind[] = ["corner", "middle", "origin"];
const NAMES: Record<SpotKind | "edge", string> = { corner: "Corner", middle: "Middle", origin: "Origin", edge: "Edge" };
/** How near the mouse has to be, in pixels. */
export const REACH = 12;

export function readSnap(saved: string | null): SnapTo {
  const out = { ...SNAP };
  try {
    const data = JSON.parse(saved ?? "") as Partial<Record<keyof SnapTo, unknown>> | null;
    for (const k of ["grid", "edge", ...KINDS] as const) if (typeof data?.[k] === "boolean") out[k] = data[k];
    if (TURNS.includes(data?.turn as number)) out.turn = data!.turn as number;
  } catch {
    // Not saved yet, or damaged.
  }
  return out;
}

export interface Spot {
  point: THREE.Vector3;
  kind: SpotKind | "edge";
}

/** Such as "Corner to edge". */
export const meeting = (from: Spot["kind"], to: Spot["kind"]) => `${NAMES[from]} to ${NAMES[to].toLowerCase()}`;

/** Every spot of a map, as plain numbers because big maps have very many. */
export class Spots {
  private at: number[] = [];
  private kind: number[] = [];
  private item: number[] = [];

  /** `models` has lines around the props that have loaded. */
  constructor(
    private map: MapData,
    models: Map<number, Float32Array>,
  ) {
    const { items, edges, faces, indices, vertices } = map;
    items.forEach((item, i) => {
      if (item.hidden) return;
      if (item.origin) this.add(item.origin, "origin", i);
      const lines = models.get(i) ?? (item.kind === "brush" ? edges.subarray(item.edges[0] * 6, (item.edges[0] + item.edges[1]) * 6) : null);
      if (!lines) return;
      const first = this.kind.length;
      for (let e = 0; e < lines.length; e += 6) {
        for (const n of [e, e + 3]) this.addOnce([lines[n], lines[n + 1], lines[n + 2]], "corner", i, first);
        if (item.kind === "brush") this.add([0, 1, 2].map((n) => (lines[e + n] + lines[e + 3 + n]) / 2), "middle", i);
      }
    });
    // The middle of every side, too.
    for (let f = 0; f < faces.length; f += 4) {
      if (items[faces[f]].hidden) continue;
      const ids = [...new Set(indices.subarray(faces[f + 1], faces[f + 1] + faces[f + 2]))];
      this.add([0, 1, 2].map((n) => ids.reduce((sum, v) => sum + vertices[v * 9 + n], 0) / ids.length), "middle", faces[f]);
    }
  }

  private add(p: ArrayLike<number>, kind: SpotKind, item: number) {
    this.at.push(p[0], p[1], p[2]);
    this.kind.push(KINDS.indexOf(kind));
    this.item.push(item);
  }

  private addOnce(p: number[], kind: SpotKind, item: number, first: number) {
    for (let i = first; i < this.kind.length; i++)
      if (this.kind[i] === 0 && Math.abs(this.at[i * 3] - p[0]) + Math.abs(this.at[i * 3 + 1] - p[1]) + Math.abs(this.at[i * 3 + 2] - p[2]) < 0.01) return;
    this.add(p, kind, item);
  }

  /** The spots of some items. */
  of(items: Set<number>): Spot[] {
    const out: Spot[] = [];
    this.item.forEach((item, i) => items.has(item) && out.push(this.spot(i)));
    return out;
  }

  private spot(i: number): Spot {
    return { point: new THREE.Vector3().fromArray(this.at, i * 3), kind: KINDS[this.kind[i]] };
  }

  /**
   * Spots close to a ray, nearest first. `scale` is how many units a pixel is at a point `t` along the ray.
   * `wanted` says which items and kinds count.
   */
  near(ray: THREE.Ray, scale: (t: number) => number, kinds: SnapTo, wanted: (item: number) => boolean, reach = REACH): (Spot & { px: number })[] {
    const { origin: o, direction: d } = ray;
    const found: { i: number; px: number }[] = [];
    const on = KINDS.map((k) => kinds[k]);
    for (let i = 0; i < this.kind.length; i++) {
      if (!on[this.kind[i]]) continue;
      const [x, y, z] = [this.at[i * 3] - o.x, this.at[i * 3 + 1] - o.y, this.at[i * 3 + 2] - o.z];
      const t = x * d.x + y * d.y + z * d.z;
      if (t <= 0) continue;
      const away = Math.sqrt(Math.max(0, x * x + y * y + z * z - t * t)) / scale(t);
      if (away <= reach && wanted(this.item[i])) found.push({ i, px: away });
    }
    return found.sort((a, b) => a.px - b.px).map(({ i, px }) => ({ ...this.spot(i), px }));
  }

  /** The edges a ray passes close to, nearest first, with the spot on each. */
  edges(ray: THREE.Ray, scale: (t: number) => number, wanted: (item: number) => boolean, reach = REACH): { point: THREE.Vector3; ends: [THREE.Vector3, THREE.Vector3]; px: number }[] {
    const { items, edges } = this.map;
    const out: ReturnType<Spots["edges"]> = [];
    const [a, b, onRay, onLine] = [new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3(), new THREE.Vector3()];
    const box = new THREE.Box3();
    items.forEach((item, i) => {
      if (item.hidden || item.kind !== "brush" || !wanted(i)) return;
      box.min.fromArray(item.low);
      box.max.fromArray(item.high);
      const far = scale(Math.max(1, a.copy(box.max).add(box.min).multiplyScalar(0.5).sub(ray.origin).dot(ray.direction) + box.max.distanceTo(box.min)));
      if (!ray.intersectsBox(box.expandByScalar(reach * far))) return;
      for (let e = item.edges[0]; e < item.edges[0] + item.edges[1]; e++) {
        a.fromArray(edges, e * 6);
        b.fromArray(edges, e * 6 + 3);
        const away = Math.sqrt(ray.distanceSqToSegment(a, b, onRay, onLine));
        const px = away / scale(Math.max(1, onRay.distanceTo(ray.origin)));
        if (px <= reach) out.push({ point: onLine.clone(), ends: [a.clone(), b.clone()], px });
      }
    });
    return out.sort((x, y) => x.px - y.px);
  }

  /** Which of these points are exactly on a corner of something else. */
  meets(points: THREE.Vector3[], skip: Set<number>): THREE.Vector3[] {
    const box = new THREE.Box3().setFromPoints(points).expandByScalar(0.1);
    const met = new Set<THREE.Vector3>();
    const p = new THREE.Vector3();
    for (let i = 0; i < this.kind.length; i++) {
      if (this.kind[i] !== 0 || !box.containsPoint(p.fromArray(this.at, i * 3)) || skip.has(this.item[i])) continue;
      for (const q of points) if (q.distanceToSquared(p) < 0.01) met.add(q);
    }
    return [...met];
  }
}

export interface Guide {
  /** The axis it lines up on. */
  axis: number;
  /** How far to move for it. */
  by: number;
  line: [THREE.Vector3, THREE.Vector3];
}

/**
 * The nearest side of something close by that a side of the box can line up with, on one axis.
 * Things count as close when they are within `far` units on the other two axes.
 */
export function lineUp(box: THREE.Box3, others: Iterable<{ low: readonly number[]; high: readonly number[] }>, axis: number, reach: number, far = 128): Guide | null {
  const [j, k] = [(axis + 1) % 3, (axis + 2) % 3];
  const [low, high] = [box.min.toArray(), box.max.toArray()];
  let best: Guide | null = null;
  let nearest = Infinity;
  for (const o of others) {
    const gaps = [j, k].map((n) => Math.max(0, o.low[n] - high[n], low[n] - o.high[n]));
    if (Math.max(...gaps) > far) continue;
    const gap = gaps[0] + gaps[1];
    for (const to of [o.low[axis], o.high[axis]])
      for (const from of [low[axis], high[axis]]) {
        const by = to - from;
        const size = Math.abs(by);
        if (size > reach || (best && (size > Math.abs(best.by) + 1e-6 || (size > Math.abs(best.by) - 1e-6 && gap >= nearest)))) continue;
        // Along the side where the two are furthest apart, so the line joins them.
        const n = Math.max(high[j], o.high[j]) - Math.min(low[j], o.low[j]) >= Math.max(high[k], o.high[k]) - Math.min(low[k], o.low[k]) ? j : k;
        const end = (v: number) => new THREE.Vector3().fromArray(low).setComponent(axis, to).setComponent(n, v);
        best = { axis, by, line: [end(Math.min(low[n], o.low[n]) - 32), end(Math.max(high[n], o.high[n]) + 32)] };
        nearest = gap;
      }
  }
  return best;
}
