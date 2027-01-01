// What the Rust side sends. Big lists arrive as raw bytes after a small JSON header.
import { invoke } from "@tauri-apps/api/core";

export type Vec3 = [number, number, number];

export interface Item {
  /** Stays the same while the map is open. */
  key: number;
  kind: "brush" | "entity";
  id: string;
  /** Class for entities, main material for brushes. */
  label: string;
  name: string;
  parent: number | null;
  hidden: boolean;
  /** Hidden, and left out of the game too. */
  skipped: boolean;
  /** Numbers of the groups it is in. */
  groups: number[];
  broken: boolean;
  origin: Vec3 | null;
  angles: Vec3;
  model: string;
  skin: number;
  scale: number;
  low: Vec3;
  high: Vec3;
  sides: number;
  /** Sides of a brush that are terrain. */
  land: number[];
  materials: number[];
  values: [string, string][];
  outputs: [string, string][];
  /** First line and number of lines in `edges`. */
  edges: [number, number];
}

/** What Hammer calls a visgroup. */
export interface Group {
  id: number;
  name: string;
  /** Red, green and blue, such as "255 128 0". */
  color: string;
  /** The group this one is in. */
  parent: number | null;
}

/** What the buttons need to know after a change. */
export interface About {
  path: string | null;
  changed: boolean;
  undo: string | null;
  redo: string | null;
  /** Names of everything done so far, oldest first. */
  done: string[];
  /** Every version undo can reach, oldest first, and whether an AI helper made it. */
  versions: [number, boolean][];
  /** What to select now, when that changed. */
  select: number[] | null;
  /** Each comes after the one it is in. */
  groups: Group[];
  /** Hidden things stay out of the game. */
  leaveOut: boolean;
}

export interface MapData {
  items: Item[];
  materials: string[];
  batches: { material: number; start: number; count: number }[];
  /** Position, normal, texture position, blend: 9 numbers for each point. */
  vertices: Float32Array;
  indices: Uint32Array;
  /** Item, first index, index count, side number: 4 numbers for each side. */
  faces: Uint32Array;
  /** Two positions for each line. */
  edges: Float32Array;
}

export interface TextureData {
  width: number;
  height: number;
  format: "dxt1" | "dxt3" | "dxt5" | "rgba";
  mips: { width: number; height: number; data: Uint8Array }[];
}

export interface MaterialData {
  map: TextureData | null;
  map2: TextureData | null;
  /** Water and mirrors: one colour, no texture. */
  plain: boolean;
  translucent: boolean;
  alphaTest: boolean;
  twoSided: boolean;
  alpha: number;
  color: Vec3;
}

export interface ModelData {
  /** Made to stand still: `prop_static`. */
  still: boolean;
  /** Can be `prop_physics`. */
  moves: boolean;
  meshes: { material: string; start: number; count: number }[];
  vertices: Float32Array;
  indices: Uint32Array;
}

export interface GameStatus {
  gmod: string | null;
  workshop_loading: boolean;
  addons: number;
  /** Games that are installed, but not ticked in Garry's Mod. */
  idle: string[];
}

/** Splits a reply into its JSON header and where the data starts. */
export function unpack(reply: ArrayBuffer): { head: unknown; at: number } {
  const length = new DataView(reply).getUint32(0, true);
  const head: unknown = JSON.parse(new TextDecoder().decode(new Uint8Array(reply, 4, length)));
  return { head, at: 4 + length };
}

export function readMap(reply: ArrayBuffer): MapData {
  const { head, at } = unpack(reply);
  const { scene, lengths } = head as { scene: MapData; lengths: number[] };
  const [v, i, f, e] = lengths;
  return {
    ...scene,
    vertices: new Float32Array(reply, at, v),
    indices: new Uint32Array(reply, at + v * 4, i),
    faces: new Uint32Array(reply, at + (v + i) * 4, f),
    edges: new Float32Array(reply, at + (v + i + f) * 4, e),
  };
}

export function readMaterial(reply: ArrayBuffer): MaterialData | null {
  const { head, at } = unpack(reply);
  type Sent = Omit<TextureData, "mips"> & { mips: [number, number, number, number][] };
  const m = head as (Omit<MaterialData, "map" | "map2"> & { map: Sent | null; map2: Sent | null }) | null;
  const texture = (t: Sent | null): TextureData | null =>
    t && {
      ...t,
      mips: t.mips.map(([width, height, start, length]) => ({ width, height, data: new Uint8Array(reply, at + start, length) })),
    };
  return m && { ...m, map: texture(m.map), map2: texture(m.map2) };
}

export function readModel(reply: ArrayBuffer): ModelData | null {
  const { head, at } = unpack(reply);
  const m = head as (Pick<ModelData, "meshes" | "still" | "moves"> & { lengths: [number, number] }) | null;
  return (
    m && {
      meshes: m.meshes,
      still: m.still,
      moves: m.moves,
      vertices: new Float32Array(reply, at, m.lengths[0]),
      indices: new Uint32Array(reply, at + m.lengths[0] * 4, m.lengths[1]),
    }
  );
}

export const loadMaterial = async (name: string) => readMaterial(await invoke<ArrayBuffer>("load_material", { name }));
export const loadModel = async (path: string, skin: number) => readModel(await invoke<ArrayBuffer>("load_model", { path, skin }));

/** Light on every side and prop. See `bake.rs` for what the numbers are. */
export interface LightData {
  lamps: number;
  /** Units between two spots of light. */
  step: number;
  size: [number, number];
  sheet: Uint32Array<ArrayBuffer>;
  faces: Uint32Array;
  props: Uint32Array;
}

/** Nothing when newer light was asked for in the meantime. */
export function readLight(reply: ArrayBuffer): LightData | null {
  const { head, at } = unpack(reply);
  const l = head as (Pick<LightData, "lamps" | "step" | "size"> & { lengths: [number, number, number] }) | null;
  if (!l) return null;
  const [s, f, p] = l.lengths;
  return {
    ...l,
    sheet: new Uint32Array(reply, at, s),
    faces: new Uint32Array(reply, at + s * 4, f),
    props: new Uint32Array(reply, at + (s + f) * 4, p),
  };
}

export const loadLight = async (ask: { fine: boolean; shadows: boolean; off: boolean; trying: boolean }) => readLight(await invoke<ArrayBuffer>("light_map", ask));

/** Surfaces only the compiler cares about: clips, triggers, sky and so on. */
export const isTool = (material: string) => material.startsWith("tools/") && !material.startsWith("tools/toolsblack");

export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;

export interface ClassKey {
  name: string;
  kind: string;
  label: string;
  default: string;
  about: string;
  choices: [string, string][];
}

/** A kind of entity, from the game's own definition files. */
export interface EntityClass {
  name: string;
  /** Made from brushes instead of being a point. */
  solid: boolean;
  about: string;
  keys: ClassKey[];
  /** What it can be told to do. */
  inputs: Signal[];
  /** What it tells others. */
  outputs: Signal[];
}

export interface Signal {
  name: string;
  /** What goes along with it: `void` for nothing, or `float`, `string` and so on. */
  kind: string;
  about: string;
}

export interface Picture {
  width: number;
  height: number;
  /** Size of the full texture. */
  size: [number, number];
  data: Uint8ClampedArray<ArrayBuffer>;
  /** Left, top, right and bottom without an unused black edge. Only for large ones. */
  shown: [number, number, number, number] | null;
}

export async function loadPicture(name: string, large = false, second = false): Promise<Picture | null> {
  const reply = await invoke<ArrayBuffer>("load_picture", { name, large, second });
  const { head, at } = unpack(reply);
  const p = head as Omit<Picture, "data"> | null;
  return p && { ...p, data: new Uint8ClampedArray(reply, at, p.width * p.height * 4) };
}

/** Materials that blend two textures. */
export const terrainMaterials = () => invoke<string[]>("terrain_materials");

/** Where props and textures come from. */
export interface Source {
  id: string;
  name: string;
  /** A few letters, only for games that players need too. */
  short: string;
}

export interface Listed {
  names: string[];
  /** Nothing for a name that is not in the list. */
  from: Map<string, Source>;
  sources: Source[];
}

/** The last lists, for panels that show one thing. */
const last: Record<"true" | "false", Listed | null> = { true: null, false: null };

export function readList(text: string): Listed {
  const [head, ...lines] = text.split("\n");
  const sources = JSON.parse(head) as Source[];
  const from = new Map<string, Source>();
  for (const line of lines) {
    const gap = line.indexOf(" ");
    from.set(line.slice(gap + 1), sources[Number(line.slice(0, gap))]);
  }
  return { names: [...from.keys()], from, sources };
}

export async function listAssets(models: boolean): Promise<Listed> {
  const list = readList(new TextDecoder().decode(await invoke<ArrayBuffer>("list_assets", { models })));
  return (last[`${models}`] = list);
}

/** The game a prop comes from, when players need that game too. */
export const gameOf = (prop: string) => {
  const source = last.true?.from.get(prop.toLowerCase().replace(/^models\//, "").replace(/\.mdl$/, ""));
  return source?.short ? source.name : "";
};

/** Names that show purple or nothing. */
export const brokenAssets = (models: boolean) => invoke<string[]>("broken_assets", { models });

/** A game that is needed to see the map well. */
export interface Need {
  id: string;
  name: string;
  /** Such as "2 models, 1 texture". */
  what: string;
  keys: number[];
}

export const mapNeeds = () => invoke<Need[]>("map_needs");

/** The parts of a prop you can't walk through, each as its corners. */
export const propShape = (path: string) => invoke<Vec3[][]>("prop_shape", { path });
