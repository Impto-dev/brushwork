// Maps that are too big for the game: counted with the game's own compiler, and made to fit.
import { invoke } from "@tauri-apps/api/core";
import { unpack, readMap } from "./map";
import type { Opened } from "./commands";
import { shortName, type Built, type Count, type Room } from "./room";

/** Shapes that touch, which can become props together. */
export interface Piece {
  name: string;
  count: number;
  /** About how many corners it takes in the finished map. */
  corners: number;
  keys: number[];
}

export interface Fit {
  /** The game can build it as it is. */
  fits: boolean;
  /** Counted when it fits, otherwise worked out. */
  corners: number;
  most: number;
  counted: Count[];
  /** The ones that save the most first. */
  pieces: Piece[];
  /** The first so many pieces are enough, tried with the game's compiler. Nothing when all of them are not. */
  enough: number | null;
}

export type Doing = { step: "count"; tries: number | null } | { step: "props"; done: number; of: number };

/** `likely` is for a map that was just made to fit. That one is counted quicker when it does. */
export const mapFit = (likely: boolean) => invoke<Fit | null>("map_fit", { likely });
export const stopFit = (doing: Doing) => invoke(doing.step === "count" ? "stop_fit" : "stop_model");

/** Turns these into props, as one step to undo. */
export async function fitToProps(pieces: Piece[]): Promise<Opened> {
  const reply = await invoke<ArrayBuffer>("fit_to_props", { groups: pieces.map((p) => [shortName(p.name), p.keys]) });
  return { map: readMap(reply), about: (unpack(reply).head as { about: Opened["about"] }).about };
}

/** Our own count is far too low on big maps, so from here on the game's compiler has to count. */
const WORTH = 0.5;
export function isBig(room: Room) {
  const c = room.counts.find((c) => c.what === "corners");
  return !!c && c.used >= c.most * WORTH;
}

/** What the game said, or what was worked out, to add later changes to. */
export const countedIn = (fit: Fit, guess: Room, time: number): Built => ({
  counted: fit.counted.length ? fit.counted : [{ what: "corners", used: fit.corners, most: fit.most }],
  guess,
  time,
});

export const fewest = (fit: Fit) => new Set(fit.pieces.slice(0, fit.enough ?? fit.pieces.length).map((_, i) => i));
export const after = (fit: Fit, picked: Set<number>) => Math.max(0, fit.corners - fit.pieces.reduce((sum, p, i) => sum + (picked.has(i) ? p.corners : 0), 0));
/** The game's compiler tried the fewest, so more than those fits too. Anything else is only worked out. */
export const isTried = (fit: Fit, picked: Set<number>) => fit.enough !== null && [...fewest(fit)].every((i) => picked.has(i));

/** "8%" for a map that needs 8% more than there is. Never nothing, because it does not fit. */
export const tooMuch = (fit: Fit) => `${Math.max(1, Math.round((fit.corners / fit.most - 1) * 100))}%`;

export function doingText(d: Doing) {
  if (d.step === "props") return d.of ? `Making props: ${d.done} of ${d.of}` : "Making props";
  if (d.tries === null) return "GMod's own tool is counting the map";
  return d.tries === 0 ? "It is too big. Looking for what would make it fit" : "Trying what has to change";
}
