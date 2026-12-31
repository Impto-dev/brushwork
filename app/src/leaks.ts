// Holes in the outer walls, found before the map is built.
import { invoke } from "@tauri-apps/api/core";
import type { Command } from "./commands";
import type { Vec3 } from "./map";

export interface Fill {
  low: Vec3;
  high: Vec3;
  material: string;
}

export interface Hole {
  /** `gap` is a gap between walls, `soft` something the game looks through, `outside` things that are in no room, `stuck` things in a wall. */
  kind: "gap" | "soft" | "outside" | "stuck";
  keys: number[];
  class: string;
  /** From something inside to the outside. */
  way: Vec3[];
  /** A block that closes it. */
  fill: Fill | null;
}

export interface Leaks {
  /** There are walls and things in the map. */
  ready: boolean;
  holes: Hole[];
  more: boolean;
}

/** Nothing when a newer look was asked for. */
export const mapLeaks = () => invoke<Leaks | null>("map_leaks");

const round = (n: number) => Math.round(n * 10) / 10;
/** How wide and tall a gap is: its two longest sides, the shorter one first. */
export function sizeOf({ low, high }: Fill): [number, number] {
  const size = low.map((n, i) => high[i] - n).sort((a, b) => b - a);
  return [round(size[1]), round(size[0])];
}

/** A name for people who don't know the game's own. */
const plain = (c: string) => (/^light(_|$)/.test(c) ? "lamp" : c.startsWith("info_player") ? "player start" : c.startsWith("prop_") ? "prop" : c);

export interface Words {
  title: string;
  /** One line for a list. */
  short: string;
  help: string;
  /** What the button that solves it says, when there is one. */
  fix: string | null;
}

export function wordsFor(h: Hole): Words {
  const many = h.keys.length;
  if (h.kind === "gap" && h.fill) {
    const [a, b] = sizeOf(h.fill);
    return { title: "There is a gap to the outside", short: `Gap of ${a} × ${b}`, help: `Garry's Mod needs a map that is closed all around. This gap is ${a} by ${b} units. Closing it puts a block with the same texture in it.`, fix: "Close the gap" };
  }
  if (h.kind === "gap") return { title: "There is a gap to the outside", short: "Gap", help: "Follow the red line from the thing inside to the outside. The gap is where it goes through a wall, floor or ceiling.", fix: null };
  if (h.kind === "soft") {
    if (h.class === "func_detail") return { title: "This wall is detail", short: "Detail in the outer wall", help: "The game looks through detail, so it does not close the map. Make it a plain wall again.", fix: "Make it a wall" };
    if (h.class) return { title: `A ${plain(h.class)} does not close the map`, short: `${h.class} in the outer wall`, help: "The game looks through it, even when it is shut. Put a wall behind it.", fix: null };
    return { title: "This does not close the map", short: "Not a real wall", help: "The game looks through terrain, water and grates. Put a plain wall behind or under it.", fix: null };
  }
  if (h.kind === "stuck") return { title: many === 1 ? `The ${plain(h.class)} is in a wall` : "Everything is inside walls", short: "Stuck in a wall", help: "Move it into the room, so the game knows where inside is.", fix: null };
  return {
    title: many === 1 ? `The ${plain(h.class)} is outside` : `${many} things are outside`,
    short: many === 1 ? `${h.class} is outside` : `${many} things are outside`,
    help: "They are not in a closed room. Move them inside, or build walls, a floor and a ceiling around them.",
    fix: null,
  };
}

/** The change that solves it. */
export function commandFor(h: Hole): Command | null {
  if (h.kind === "gap" && h.fill) return { do: "addBlock", low: h.fill.low, high: h.fill.high, material: h.fill.material };
  if (h.kind === "soft" && h.class === "func_detail") return { do: "untie", keys: h.keys };
  return null;
}

/** What the bar at the bottom says. */
export const countText = (l: Leaks) => (!l.holes.length ? "No holes" : l.holes.length === 1 ? "1 hole in the map" : `${l.holes.length}${l.more ? "+" : ""} holes in the map`);

/** A point on the way, from 0 at its start to 1 at its end. */
export function pointOn(way: Vec3[], part: number): Vec3 {
  const steps = way.slice(1).map((p, i) => Math.hypot(...p.map((n, a) => n - way[i][a])));
  let left = Math.min(1, Math.max(0, part)) * steps.reduce((a, b) => a + b, 0);
  for (const [i, long] of steps.entries()) {
    if (left <= long && long > 0) return way[i].map((n, a) => n + ((way[i + 1][a] - n) * left) / long) as Vec3;
    left -= long;
  }
  return way[way.length - 1];
}

/** Whether a change just now opened a map that was closed. */
export const justOpened = (before: Leaks | null, now: Leaks) => !!before?.ready && !before.holes.length && now.holes.length > 0;
