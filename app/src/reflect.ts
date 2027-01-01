// Reflections: shiny things show pictures of the map, and only the game can take those.
import { invoke } from "@tauri-apps/api/core";
import type { Command } from "./commands";
import type { Vec3 } from "./map";

/** A place where the game takes a picture all around. */
export interface Point {
  key: number;
  name: string;
  at: Vec3;
  /** As it is in the map. */
  size: string;
  made: boolean;
}

export interface Reflections {
  points: Point[];
  /** Places that have none yet. */
  missing: Vec3[];
  /** The map has a hole, so nobody can say where they are missing. */
  open: boolean;
  /** Something in the map reflects. */
  shiny: boolean;
  /** The map changed since the pictures were taken. */
  changed: boolean;
  /** For who the pictures are: games with HDR on, and with it off. */
  hdr: boolean;
  plain: boolean;
  /** The game has the map as it is now. */
  built: boolean;
}

/** Nothing when a newer look was asked for. */
export const reflections = () => invoke<Reflections | null>("reflections");

/** What the game calls each size of a picture, and how wide it is. */
export const SIZES = [
  ["5", "Small (16)"],
  ["6", "Normal (32)"],
  ["7", "Sharp (64)"],
  ["8", "Very sharp (128)"],
] as const;
const USUAL = "6";
/** The size they all have, or nothing when they differ. */
export function sizeOf(points: Point[]): string {
  const all = new Set(points.map((p) => (Number(p.size) ? p.size : USUAL)));
  return all.size > 1 ? "" : ([...all][0] ?? USUAL);
}

export const placeAll = (at: Vec3[], size: string): Command => ({ do: "addEntities", list: at.map((origin) => ({ class: "env_cubemap", origin, values: [["cubemapsize", size || USUAL]] })) });
export const resize = (points: Point[], size: string): Command => ({ do: "setValues", keys: points.map((p) => p.key), values: [["cubemapsize", size]] });

/** Whether to offer them after a build. */
export const worthIt = (r: Reflections) => r.shiny && !r.open && (r.points.some((p) => !p.made) || (!r.points.length && r.missing.length > 0));

/** Why there can be no pictures, in words that say what to do. */
export const whyNone = (r: Reflections) => (r.points.length || r.missing.length ? null : r.open ? "The map has a hole. Close it first." : "There is no room to take pictures in. Build a closed room with a light in it first.");

export const nameOf = (p: Point, n: number) => p.name || `Point ${n + 1}`;

export type For = "both" | "hdr" | "plain";
export const kinds = (f: For) => ({ hdr: f !== "plain", plain: f !== "hdr" });

/** What the share window says about them. */
export function shareWords(r: Reflections | null): string {
  if (!r?.shiny) return "";
  if (!r.points.some((p) => p.made)) return "without reflections";
  return r.changed || r.points.some((p) => !p.made) ? "with older reflections" : "with reflections";
}
