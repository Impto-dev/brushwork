import { invoke } from "@tauri-apps/api/core";
import type { Vec3 } from "./map";
import type { Report, Values } from "./scripts";
import { readMap, unpack, type About, type MapData } from "./map";

/** One side of one brush. */
export interface FaceId {
  key: number;
  side: number;
}

/** Moves or turns one thing. A class also makes it another kind of entity. */
export interface Step {
  key: number;
  matrix: number[];
  class?: string | null;
}

export type How = "raise" | "lower" | "smooth" | "flatten" | "rough" | "first" | "second";
export type Form = "hills" | "peaks" | "valley" | "island" | "crater" | "picture";

/** New land, as the Rust side makes it. */
export interface Land {
  middle: Vec3;
  form: Form;
  width: number;
  height: number;
  /** From 0 to 1. */
  rough: number;
  /** Another number gives another shape of the same kind. */
  seed: number;
  /** Flat along the edges. */
  edges: boolean;
  /** The second texture where it is steep. */
  steep: boolean;
  material: string;
  /** Brightness from 0 to 1, row by row from the top. */
  picture: { width: number; values: number[] } | null;
  /** Sky, sun and a player start too. */
  ready: boolean;
}

/** Every change to a map. The Rust side checks each one before it touches the map. */
export type Command =
  | { do: "addBlock"; low: Vec3; high: Vec3; material: string }
  | { do: "addEntity"; class: string; origin: Vec3; values: [string, string][] }
  | { do: "addEntities"; list: { class: string; origin: Vec3; values: [string, string][] }[] }
  | { do: "each"; list: Step[] }
  | { do: "delete"; keys: number[] }
  | { do: "duplicate"; keys: number[]; by: Vec3 }
  | { do: "transform"; keys: number[]; matrix: number[]; textureLock: boolean }
  | { do: "pushFace"; face: FaceId; by: number }
  | { do: "extrude"; face: FaceId; by: number }
  | { do: "drawOnFace"; face: FaceId; corners: Vec3[]; by: number; material: string }
  | { do: "cut"; keys: number[]; point: Vec3; normal: Vec3 }
  | { do: "hollow"; keys: number[]; wall: number }
  | { do: "room"; low: Vec3; high: Vec3; wall: number; material: string }
  | { do: "opening"; face: FaceId; corners: Vec3[] }
  | { do: "stairs" | "ramp"; low: Vec3; high: Vec3; up: { axis: number; back: boolean }; material: string }
  | { do: "paint"; faces: FaceId[]; keys: number[]; material: string }
  | { do: "texture"; faces: FaceId[]; shift: [number | null, number | null]; scale: [number | null, number | null]; turn: number }
  | { do: "fitTexture"; faces: FaceId[]; size: [number, number]; start?: [number, number]; straight?: boolean }
  | { do: "alignTexture"; faces: FaceId[] }
  | { do: "setValues"; keys: number[]; values: [string, string][] }
  | { do: "tie"; keys: number[]; class: string }
  | { do: "make"; keys: number[]; class: string; values: [string, string][]; material?: string }
  | { do: "link"; list: { key: number; outputs?: [string, string][]; name?: string }[] }
  | { do: "all"; list: Command[] }
  | { do: "untie"; keys: number[] }
  | ({ do: "addLand" } & Land)
  | { do: "sculpt"; how: How; dabs: Vec3[]; normal: Vec3; size: number; strength: number; edges: boolean }
  | { do: "paintLand"; keys: number[]; steep: boolean; low: boolean }
  | { do: "path"; points: Vec3[]; lifts: number[]; normal: Vec3; width: number; soft: number; dig: number; level: boolean; paint: boolean }
  | { do: "bend"; faces: FaceId[] }
  | { do: "hide"; keys: number[]; hide: boolean }
  | { do: "leaveHidden"; on: boolean }
  | { do: "addGroup"; name: string; keys: number[]; parent?: number | null }
  | { do: "putInGroup"; keys: number[]; group: number | null; also?: boolean }
  | { do: "changeGroup"; group: number; name?: string; color?: string }
  | { do: "moveGroup"; group: number; parent: number | null }
  | { do: "removeGroup"; group: number }
  | { do: "script"; script: string; at: Vec3[]; keys: number[]; values: Values; material: string };

export interface Opened {
  map: MapData;
  about: About;
}

const whole = (reply: ArrayBuffer): Opened => ({ map: readMap(reply), about: (unpack(reply).head as { about: About }).about });

export const openMap = async (path: string) => whole(await invoke<ArrayBuffer>("open_map", { path }));
export const newMap = async () => whole(await invoke<ArrayBuffer>("new_map"));
export const restoreWork = async (folder: string) => whole(await invoke<ArrayBuffer>("restore_work", { folder }));
export const editMap = async (command: Command) => whole(await invoke<ArrayBuffer>("edit_map", { change: command }));
export const undoMap = async (redo: boolean) => whole(await invoke<ArrayBuffer>("undo", { redo }));

/** The open map after a helper changed it. */
export const currentMap = async () => whole(await invoke<ArrayBuffer>("current_map"));
/** Goes back to an older version of the open map. */
export const undoTo = async (number: number) => whole(await invoke<ArrayBuffer>("undo_to", { number }));

/** What a command would change, without changing it. */
export async function previewMap(command: Command): Promise<{ map: MapData; hide: number[]; report: Report | null }> {
  const reply = await invoke<ArrayBuffer>("preview", { change: command });
  return { map: readMap(reply), ...(unpack(reply).head as { about: { hide: number[]; report: Report | null } }).about };
}
