// Settings of the terrain tool, and which terrain belongs together.
import * as THREE from "three";
import type { FaceId, Form, How, Land } from "../commands";
import type { Item, MapData, Vec3 } from "../map";

export type LandPart = "new" | "shape" | "paint" | "path";
export type Shaping = Extract<How, "raise" | "lower" | "smooth" | "flatten" | "rough">;
export type PathKind = "footpath" | "road" | "riverbed";

export interface LandSettings {
  part: LandPart;
  how: Shaping;
  /** Paints with the second texture instead of the first. */
  second: boolean;
  /** How wide the brush is. */
  size: number;
  /** From 0 to 1. */
  strength: number;
  /** Points on the outer edge stay where they are. */
  edges: boolean;
  fresh: Omit<Land, "middle">;
  path: { kind: PathKind; width: number; soft: number; dig: number; level: boolean; paint: boolean };
}

export const LAND_SIZES = [32, 4096] as const;
export const WIDTHS = [512, 1024, 1536, 2048, 3072, 4096, 6144, 8192, 12288, 16384];
export const PATHS: Record<PathKind, Pick<LandSettings["path"], "width" | "soft" | "dig">> = {
  footpath: { width: 96, soft: 128, dig: 0 },
  road: { width: 256, soft: 192, dig: 0 },
  riverbed: { width: 288, soft: 160, dig: 72 },
};
export const LAND: LandSettings = {
  part: "shape",
  how: "raise",
  second: true,
  size: 512,
  strength: 0.5,
  edges: false,
  fresh: { form: "hills", width: 2048, height: 384, rough: 0.25, seed: 1, edges: true, steep: true, material: "nature/blendgrassdirt01", picture: null, ready: true },
  path: { kind: "footpath", ...PATHS.footpath, level: true, paint: true },
};
/** More dabs than anyone makes in one go. */
export const MOST_DABS = 3000;

const HOWS: Shaping[] = ["raise", "lower", "smooth", "flatten", "rough"];
const FORMS: Form[] = ["hills", "peaks", "valley", "island", "crater"];

/** What was saved, with anything odd replaced. A picture is not kept. */
export function readLand(saved: string | null): LandSettings {
  let s: Partial<LandSettings> = {};
  try {
    s = (JSON.parse(saved ?? "null") as Partial<LandSettings> | null) ?? {};
  } catch {
    // Damaged.
  }
  const number = (n: unknown, or: number, low: number, high: number) => (typeof n === "number" && Number.isFinite(n) ? Math.min(high, Math.max(low, n)) : or);
  const tick = (t: unknown, or: boolean) => (typeof t === "boolean" ? t : or);
  const one = <T,>(v: unknown, all: readonly T[], or: T) => (all.includes(v as T) ? (v as T) : or);
  const [f, p] = [s.fresh ?? LAND.fresh, s.path ?? LAND.path];
  const [F, P] = [LAND.fresh, LAND.path];
  return {
    part: "shape",
    how: one(s.how, HOWS, LAND.how),
    second: tick(s.second, LAND.second),
    size: number(s.size, LAND.size, ...LAND_SIZES),
    strength: number(s.strength, LAND.strength, 0.05, 1),
    edges: tick(s.edges, LAND.edges),
    fresh: {
      form: one(f.form, FORMS, F.form),
      width: one(f.width, WIDTHS, F.width),
      height: number(f.height, F.height, 0, 2048),
      rough: number(f.rough, F.rough, 0, 1),
      seed: Math.round(number(f.seed, F.seed, 0, 1e6)),
      edges: tick(f.edges, F.edges),
      steep: tick(f.steep, F.steep),
      material: typeof f.material === "string" && f.material ? f.material : F.material,
      picture: null,
      ready: tick(f.ready, F.ready),
    },
    path: {
      kind: one(p.kind, Object.keys(PATHS) as PathKind[], P.kind),
      width: number(p.width, P.width, 32, 1024),
      soft: number(p.soft, P.soft, 0, 1024),
      dig: number(p.dig, P.dig, 0, 512),
      level: tick(p.level, P.level),
      paint: tick(p.paint, P.paint),
    },
  };
}

const OTHER: Record<Shaping, Shaping> = { raise: "lower", lower: "raise", smooth: "rough", rough: "smooth", flatten: "flatten" };

/** What the brush does with the keys that are down. Shift is the opposite, Ctrl smooths. */
export function howOf(s: LandSettings, shift: boolean, ctrl: boolean): How {
  if (s.part === "paint") return s.second !== shift ? "second" : "first";
  if (ctrl) return "smooth";
  return shift ? OTHER[s.how] : s.how;
}

export const HOW_NAMES: Record<How, string> = { raise: "Raise", lower: "Lower", smooth: "Smooth", flatten: "Flatten", rough: "Rough", first: "Paint", second: "Paint" };

/** Even steps from one spot to the next, without the first. */
export function between(from: THREE.Vector3, to: THREE.Vector3, step: number): THREE.Vector3[] {
  const far = from.distanceTo(to);
  const many = Math.min(400, Math.floor(far / step));
  return Array.from({ length: many }, (_, i) => from.clone().lerp(to, ((i + 1) * step) / far));
}

/** The line a path follows. The Rust side bends it the same way. */
export function bend(points: Vec3[], each = 16): THREE.Vector3[] {
  if (points.length < 2) return points.map((p) => new THREE.Vector3(...p));
  const last = points.length - 1;
  const out: THREE.Vector3[] = [];
  for (let i = 0; i < last; i++) {
    const [a, b, c, d] = [-1, 0, 1, 2].map((k) => points[Math.min(last, Math.max(0, i + k))]);
    for (let s = 0; s < each; s++) {
      const t = s / each;
      const one = (n: number) => 0.5 * (2 * b[n] + (c[n] - a[n]) * t + (2 * a[n] - 5 * b[n] + 4 * c[n] - d[n]) * t * t + (3 * b[n] - a[n] - 3 * c[n] + d[n]) * t * t * t);
      out.push(new THREE.Vector3(one(0), one(1), one(2)));
    }
  }
  return [...out, new THREE.Vector3(...points[last])];
}

export interface LandGroup {
  keys: number[];
  faces: FaceId[];
  /** What most of it is made of. */
  material: string;
}

const isLand = (i: Item) => i.land.length > 0 && !i.hidden;
export const hasLand = (map: MapData | null) => !!map?.items.some(isLand);

/** All terrain that touches one piece, or the first terrain in the map. */
export function landWith(map: MapData, key: number | null): LandGroup | null {
  const all = map.items.map((item, i) => ({ item, i })).filter(({ item }) => isLand(item));
  const first = all.find(({ item }) => item.key === key) ?? all[0];
  if (!first) return null;
  const left = new Set(all);
  left.delete(first);
  const found = [first];
  // Bent ground can be higher or lower than the piece beside it, so only the sides have to meet.
  const touch = (a: Item, b: Item) => [0, 1, 2].every((n) => a.low[n] <= b.high[n] + 1 && b.low[n] <= a.high[n] + 1);
  for (const at of found)
    for (const other of left)
      if (touch(at.item, other.item)) {
        left.delete(other);
        found.push(other);
      }
  const own = new Map(found.map(({ item, i }) => [i, item]));
  const times = new Map<number, number>();
  for (let f = 0; f < map.faces.length; f += 4) {
    if (!own.get(map.faces[f])?.land.includes(map.faces[f + 3])) continue;
    const batch = map.batches.find((b) => map.faces[f + 1] < b.start + b.count)!;
    times.set(batch.material, (times.get(batch.material) ?? 0) + 1);
  }
  const [most] = [...times].sort((a, b) => b[1] - a[1]);
  return {
    keys: found.map(({ item }) => item.key),
    faces: found.flatMap(({ item }) => item.land.map((side) => ({ key: item.key, side }))),
    material: most ? map.materials[most[0]] : "",
  };
}

const WORDS = ["grass", "dirt", "sand", "rock", "gravel", "mud", "snow", "concrete", "asphalt", "road", "cliff", "forest", "leaves", "moss", "cobble", "rubble", "debris", "ground", "tile", "brick", "swamp", "toxic", "milground", "conc"];
const NICE: Record<string, string> = { milground: "Dry ground", conc: "Concrete" };

/** Names for the two textures, read from the name of the material. */
export function texturesOf(material: string): [string, string] {
  let name = (material.split("/").pop() ?? "").toLowerCase();
  const found: string[] = [];
  while (name && found.length < 2) {
    const word = WORDS.filter((w) => name.startsWith(w)).sort((a, b) => b.length - a.length)[0];
    if (word) found.push(NICE[word] ?? word[0].toUpperCase() + word.slice(1));
    name = name.slice(word?.length ?? 1);
  }
  return found.length === 2 && found[0] !== found[1] ? [found[0], found[1]] : ["First texture", "Second texture"];
}

/** A picture as heights. It is squeezed into a square. */
export async function shadesOf(file: Blob): Promise<NonNullable<Land["picture"]>> {
  // As many as the largest land has points.
  const width = 129;
  const image = await createImageBitmap(file, { resizeWidth: width, resizeHeight: width, resizeQuality: "high" });
  const canvas = new OffscreenCanvas(width, width);
  const draw = canvas.getContext("2d")!;
  draw.drawImage(image, 0, 0);
  image.close();
  return { width, values: greys(draw.getImageData(0, 0, width, width).data) };
}

/** Uses the whole range, so a pale picture still gives hills. */
export function greys(data: Uint8ClampedArray): number[] {
  const all = Array.from({ length: data.length / 4 }, (_, i) => (data[i * 4] * 0.299 + data[i * 4 + 1] * 0.587 + data[i * 4 + 2] * 0.114) * (data[i * 4 + 3] / 255));
  const [low, high] = all.reduce(([l, h], n) => [Math.min(l, n), Math.max(h, n)], [Infinity, -Infinity]);
  return all.map((n) => (high - low < 1 ? 0 : Math.min(1, Math.round(((n - low) / (high - low)) * 1000) / 1000)));
}
