// What the Rust side sends. Big lists arrive as raw bytes after a small JSON header.
import { invoke } from "@tauri-apps/api/core";

export type Vec3 = [number, number, number];

export interface Item {
  kind: "brush" | "entity";
  id: string;
  /** Class for entities, main material for brushes. */
  label: string;
  name: string;
  parent: number | null;
  hidden: boolean;
  broken: boolean;
  origin: Vec3 | null;
  angles: Vec3;
  model: string;
  skin: number;
  scale: number;
  low: Vec3;
  high: Vec3;
  sides: number;
  materials: number[];
  values: [string, string][];
  outputs: [string, string][];
  /** First line and number of lines in `edges`. */
  edges: [number, number];
}

export interface MapData {
  path: string;
  items: Item[];
  materials: string[];
  batches: { material: number; start: number; count: number }[];
  /** Position, normal, texture position, blend: 9 numbers for each point. */
  vertices: Float32Array;
  indices: Uint32Array;
  /** Item, first index, index count for each side. */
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
  meshes: { material: string; start: number; count: number }[];
  vertices: Float32Array;
  indices: Uint32Array;
}

export interface GameStatus {
  gmod: string | null;
  workshop_loading: boolean;
  addons: number;
}

/** Splits a reply into its JSON header and where the data starts. */
export function unpack(reply: ArrayBuffer): { head: unknown; at: number } {
  const length = new DataView(reply).getUint32(0, true);
  const head: unknown = JSON.parse(new TextDecoder().decode(new Uint8Array(reply, 4, length)));
  return { head, at: 4 + length };
}

export function readMap(reply: ArrayBuffer): MapData {
  const { head, at } = unpack(reply);
  const { path, scene, lengths } = head as { path: string; scene: Omit<MapData, "path">; lengths: number[] };
  const [v, i, f, e] = lengths;
  return {
    ...scene,
    path,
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
  const m = head as (Pick<ModelData, "meshes"> & { lengths: [number, number] }) | null;
  return (
    m && {
      meshes: m.meshes,
      vertices: new Float32Array(reply, at, m.lengths[0]),
      indices: new Uint32Array(reply, at + m.lengths[0] * 4, m.lengths[1]),
    }
  );
}

export const openMap = async (path: string) => readMap(await invoke<ArrayBuffer>("open_map", { path }));
export const loadMaterial = async (name: string) => readMaterial(await invoke<ArrayBuffer>("load_material", { name }));
export const loadModel = async (path: string, skin: number) => readModel(await invoke<ArrayBuffer>("load_model", { path, skin }));

/** Surfaces only the compiler cares about: clips, triggers, sky and so on. */
export const isTool = (material: string) => material.startsWith("tools/") && !material.startsWith("tools/toolsblack");

export const fileName = (path: string) => path.split(/[\\/]/).pop() ?? path;
