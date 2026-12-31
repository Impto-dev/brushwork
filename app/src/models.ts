// Models from Blender and other programs: what the Rust side knows about them, and sums about size.
import { invoke } from "@tauri-apps/api/core";
import { type Opened } from "./commands";
import { fileName, readMap, unpack, type MapData, type Vec3 } from "./map";

export type Use = "prop" | "blocks" | "climb" | "bump" | "leave";
export type Bump = "shape" | "simple" | "nothing";

export interface ModelSettings {
  /** Map units for one metre in the file. */
  unit: number;
  /** The file has Z up, although its kind normally has Y up. */
  upright: boolean;
  bump: Bump;
  sound: string;
  uses: Record<string, Use>;
  /** Textures of the game to use instead of those in the file. */
  swaps: Record<string, string>;
}

export const TRUE_SIZE = 39.37;
export const SETTINGS: ModelSettings = { unit: TRUE_SIZE, upright: false, bump: "shape", sound: "default", uses: {}, swaps: {} };
export const SOUNDS = ["default", "wood", "metal", "concrete", "brick", "glass", "plastic", "tile", "dirt", "grass", "rubber", "carpet"];

/** A model that was brought in. */
export interface Card {
  name: string;
  file: string;
  settings: ModelSettings;
  made: { blocks: unknown[]; ladders: unknown[]; prop: boolean; triangles: number; size: Vec3; notes: string[] };
  /** When, in milliseconds. */
  time: number;
  follow: boolean;
  older: boolean;
  changes: string[];
}

export interface Own {
  /** Where they are in the game's folders, such as `brushwork/k3f9x2`. */
  home: string;
  cards: Card[];
}

export interface Paint {
  name: string;
  color: [number, number, number, number];
  picture: string | null;
  see: "solid" | "holes" | "through";
  twoSided: boolean;
}

/** A file that was read, but not made yet. */
export interface ModelFile {
  file: string;
  /** `start` counts corners. A group is a paint, its first corner and how many. */
  objects: { name: string; triangles: number; start: number; groups: [number, number, number][] }[];
  paints: Paint[];
  notes: string[];
  card: Card | null;
  /** The card is about this version of the file. */
  fresh: boolean;
  /** Place, normal and texture position: 8 numbers for each corner. In metres, with Z up. */
  numbers: Float32Array;
}

/** What players bump into, and the blocks. Each is a list of loose triangles, in map units. */
export interface ModelParts {
  base: Vec3;
  bumps: number[];
  blocks: [string, number][];
  numbers: Float32Array;
}

function readNumbers<T>(reply: ArrayBuffer): T & { numbers: Float32Array } {
  const { head, at } = unpack(reply);
  return { ...(head as T), numbers: new Float32Array(reply, at, (head as { length: number }).length) };
}

export const ownModels = () => invoke<Own>("own_models");
export const askModel = () => invoke<string | null>("ask_model");
export const readModelFile = async (file: string) => readNumbers<Omit<ModelFile, "numbers">>(await invoke<ArrayBuffer>("read_model", { file }));
export const modelParts = async (file: string, settings: ModelSettings) => readNumbers<Omit<ModelParts, "numbers">>(await invoke<ArrayBuffer>("model_parts", { file, settings }));
export const makeModel = (file: string, settings: ModelSettings) => invoke<Card>("make_model", { file, settings });
export const stopModel = () => invoke<void>("stop_model");
export const followModels = (names: string[]) => invoke<{ card: Card | null; error: string; name: string }[]>("follow_models", { names });
export const modelBack = (name: string) => invoke<Card>("model_back", { name });
export const followFile = (name: string, on: boolean) => invoke<Card>("follow_file", { name, on });
export const openInBlender = (name: string) => invoke<void>("open_in_blender", { name });
export async function placeModel(ask: { name: string; class: string; origin: Vec3; values: [string, string][] }): Promise<Opened> {
  const reply = await invoke<ArrayBuffer>("place_model", ask);
  return { map: readMap(reply), about: (unpack(reply).head as { about: Opened["about"] }).about };
}

const KINDS = /\.(blend|fbx|glb|gltf|obj)$/i;
export const isModelFile = (path: string) => KINDS.test(path);
export const needsBlender = (path: string) => /\.(blend|fbx)$/i.test(path);

export const pathOf = (home: string, name: string) => `models/${home}/${name}.mdl`;

/** The card of a model in the map. One that also has blocks ends in `_prop` there. */
export function cardOf(own: Own, model: string): Card | null {
  const start = `models/${own.home}/`;
  const path = model.toLowerCase().replaceAll("\\", "/");
  if (!own.home || !path.startsWith(start) || !path.endsWith(".mdl")) return null;
  const name = path.slice(start.length, -4);
  const find = (n: string) => own.cards.find((c) => c.name === n) ?? null;
  return find(name) ?? (name.endsWith("_prop") ? find(name.slice(0, -5)) : null);
}

/** More than a prop: it goes into the map in another way. */
export const inParts = (c: Card) => c.made.blocks.length > 0 || c.made.ladders.length > 0;

/** How often each of them is in the map as a prop. */
export function counted(own: Own, map: MapData | null): Map<string, number> {
  const out = new Map<string, number>();
  if (!own.cards.length) return out;
  for (const i of map?.items ?? []) {
    const c = i.model ? cardOf(own, i.model) : null;
    if (c) out.set(c.name, (out.get(c.name) ?? 0) + 1);
  }
  return out;
}

/** Width, depth and height in metres, of what is not left out. */
export function metres(f: ModelFile, s: ModelSettings): Vec3 {
  const low = [Infinity, Infinity, Infinity];
  const high = [-Infinity, -Infinity, -Infinity];
  for (const o of f.objects) {
    if (s.uses[o.name] === "leave") continue;
    for (let i = o.start * 8; i < (o.start + o.triangles * 3) * 8; i += 8)
      for (let n = 0; n < 3; n++) {
        low[n] = Math.min(low[n], f.numbers[i + n]);
        high[n] = Math.max(high[n], f.numbers[i + n]);
      }
  }
  const [x, y, z] = low.map((l, n) => Math.max(0, high[n] - l));
  return s.upright ? [x, z, y] : [x, y, z];
}

const PLAYER = 72;
/** How large something is next to a player, in words. */
export function tall(height: number): string {
  const n = height / PLAYER;
  if (n < 0.15) return "smaller than a shoe box";
  if (n < 0.4) return "up to a player's knees";
  if (n < 0.8) return "about half a player tall";
  if (n < 1.3) return "about as tall as a player";
  return `about ${n < 3 ? (Math.round(n * 2) / 2).toString() : Math.round(n)} players tall`;
}

export function ago(time: number, now: number): string {
  const s = Math.max(0, Math.round((now - time) / 1000));
  const of = (n: number, what: string) => `${n} ${what}${n === 1 ? "" : "s"} ago`;
  if (s < 5) return "just now";
  if (s < 60) return of(s, "second");
  if (s < 3600) return of(Math.floor(s / 60), "minute");
  if (s < 86400) return of(Math.floor(s / 3600), "hour");
  return of(Math.floor(s / 86400), "day");
}

/** Every object used the same way. */
export const allAs = (f: ModelFile, use: Use): Record<string, Use> => (use === "prop" ? {} : Object.fromEntries(f.objects.map((o) => [o.name, use])));

export const sameSettings = (a: ModelSettings, b: ModelSettings) => {
  const plain = (s: ModelSettings) => {
    const list = (o: Record<string, string>, none: string) => Object.entries(o).filter(([, v]) => v && v !== none).sort();
    return JSON.stringify([s.unit, s.upright, s.bump, s.sound, list(s.uses, "prop"), list(s.swaps, "")]);
  };
  return plain(a) === plain(b);
};

export const shortName = (file: string) => fileName(file).replace(/\.[^.]+$/, "").replaceAll("_", " ");
