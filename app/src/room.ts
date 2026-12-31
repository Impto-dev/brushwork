// How full a map is. The game allows only so many of each thing.
import { invoke } from "@tauri-apps/api/core";
import { readMap, unpack } from "./map";
import type { Opened } from "./commands";

export type What = "corners" | "joins" | "faces" | "portals" | "planes" | "live" | "brushes" | "sides" | "entities" | "models" | "land" | "placements" | "textures" | "overlays" | "staticProps" | "switched" | "areas" | "cubemaps";

export interface Count {
  what: What;
  used: number;
  most: number;
}

export type By = "thing" | "texture" | "class";

/** Some of the map, and how much of the room it takes. */
export interface Group {
  by: By;
  name: string;
  count: number;
  corners: number;
  faces: number;
  live: number;
  keys: number[];
  /** It can become a prop. */
  prop: boolean;
}

export interface Room {
  counts: Count[];
  groups: Group[];
  /** Small brushes that could be detail. Those that touch are together. */
  small: number[][];
  /** Props that act like moving ones, but nothing moves them. */
  idle: number[];
}

/** What the game counted in a finished map, and what we thought at that moment. */
export interface Built {
  counted: Count[];
  guess: Room;
  time: number;
}

export type Fix = { do: "props"; keys: number[]; name: string } | { do: "detail"; groups: number[][] } | { do: "still"; keys: number[] };

export const mapRoom = () => invoke<Room>("map_room");

/** Changes the map to make room, as one step to undo. */
export async function makeRoom(fix: Fix): Promise<Opened> {
  const reply = await (fix.do === "props"
    ? invoke<ArrayBuffer>("brushes_to_props", { keys: fix.keys, name: fix.name })
    : fix.do === "detail"
      ? invoke<ArrayBuffer>("make_detail", { groups: fix.groups })
      : invoke<ArrayBuffer>("make_still", { keys: fix.keys }));
  return { map: readMap(reply), about: (unpack(reply).head as { about: Opened["about"] }).about };
}

interface Kind {
  name: string;
  /** For Beginner, which has no other place to learn it. */
  why: string;
  /** What to list as using it, most useful first. */
  by: By[];
  size?: "corners" | "faces" | "live" | "count";
  fix?: Fix["do"];
}

const SHAPES = { by: ["thing", "texture"] as By[], fix: "props" as const };

export const KINDS: Record<What, Kind> = {
  corners: { ...SHAPES, name: "Corners", size: "corners", why: "Small and round shapes have many corners." },
  joins: { ...SHAPES, name: "T-junctions", size: "corners", why: "Every place where a small shape touches the middle of a bigger one adds some." },
  faces: { ...SHAPES, name: "Faces", size: "faces", why: "Every side you can see is a face, and long walls are cut into several." },
  planes: { ...SHAPES, name: "Planes", size: "faces", why: "Every new angle or position of a side adds some." },
  placements: { ...SHAPES, name: "Texture placements", size: "faces", why: "Every other way to put a texture on a side adds one." },
  brushes: { ...SHAPES, name: "Brushes", size: "count", why: "Every block is one." },
  sides: { ...SHAPES, name: "Brush sides", size: "faces", why: "Round shapes have many sides." },
  portals: { name: "Spaces to look through", by: [], fix: "detail", why: "The game cuts the air around each brush into pieces. Small brushes make many of them." },
  live: { name: "Live entities", by: ["class"], size: "live", fix: "still", why: "Doors, moving props and players all need one while you play, so leave some free." },
  entities: { name: "Entities", by: ["class"], size: "count", why: "Every light, prop and spawn is one." },
  staticProps: { name: "Static props", by: [], why: "Remove some props that players hardly see." },
  models: { name: "Brush entities", by: ["class"], size: "count", why: "Every door, button or trigger made of blocks is one." },
  land: { name: "Terrain pieces", by: [], why: "Use fewer and larger pieces of land." },
  textures: { name: "Textures", by: [], why: "Use the same textures more often." },
  overlays: { name: "Overlays", by: [], why: "Remove some signs and stains." },
  switched: { name: "Lamps that switch", by: [], why: "Lamps with the same name count as one. Give those that switch together the same name." },
  areas: { name: "Areas", by: [], why: "Remove some area portals." },
  cubemaps: { name: "Cubemaps", by: [], why: "Remove some, one in each room is enough." },
};

/** Groups that use some of this. The largest come first. */
export function usersOf(room: Room, what: What, by: By): { group: Group; size: number }[] {
  const { size } = KINDS[what];
  if (!size) return [];
  const all = room.groups.filter((g) => g.by === by && (what !== "models" || /^(func|trigger)_/.test(g.name)));
  return all
    .map((group) => ({ group, size: group[size] }))
    .filter((u) => u.size > 0)
    .sort((a, b) => b.size - a.size);
}

/** How full the map is now. What changed since the last build is added to what the game counted then. */
export function roomNow(room: Room, built: Built | null): Count[] {
  const before = new Map(built?.guess.counts.map((c) => [c.what, c.used]));
  const real = new Map(built?.counted.map((c) => [c.what, c]));
  const list = room.counts.map((c) => {
    const [was, then] = [real.get(c.what), before.get(c.what)];
    return was && then !== undefined ? { ...was, used: Math.max(0, was.used + c.used - then) } : c;
  });
  const known = new Set(list.map((c) => c.what));
  return fullestFirst([...list, ...(built?.counted ?? []).filter((c) => !known.has(c.what))]);
}

export const fullness = (c: Count) => c.used / c.most;
export const fullestFirst = (all: Count[]) => [...all].sort((a, b) => fullness(b) - fullness(a));

/** From here on it is worth a warning. */
const NEARLY = 0.8;
export const levelOf = (c: Count) => (fullness(c) >= 0.95 ? "hot" : fullness(c) >= NEARLY ? "mid" : "");
/** The one to warn about, if any. The list has the fullest first. */
export const warningIn = (now: Count[]): Count | null => (now[0] && levelOf(now[0]) ? now[0] : null);

export type Shown = "percent" | "number";
export const readShown = (): Shown => (localStorage.getItem("room as") === "number" ? "number" : "percent");

const number = (n: number) => n.toLocaleString("en");
/** Never says 100% while something still fits. */
export function percent(used: number, most: number) {
  const p = (used / most) * 100;
  if (used > 0 && p < 1) return "<1%";
  return `${used < most ? Math.min(99, Math.round(p)) : Math.round(p)}%`;
}
/** For parts of the map, which are often small. */
export const amount = (used: number, most: number, as: Shown) => (as === "number" ? number(used) : used * 10 < most ? `${((used / most) * 100).toFixed(1)}%` : percent(used, most));
export const level = (c: Count, as: Shown) => (as === "percent" ? percent(c.used, c.most) : `${number(c.used)} of ${number(c.most)}`);
export const warning = (c: Count, as: Shown) => `${KINDS[c.what].name} ${level(c, as)}${as === "percent" ? " full" : ""}`;

export const brushesText = (n: number) => (n === 1 ? "1 brush" : `${number(n)} brushes`);
/** The last part of a texture's name. */
export const shortName = (name: string) => name.slice(name.lastIndexOf("/") + 1) || "No texture";

/** What would make room, for the whole map at once. */
export function fixAll(room: Room, what: What): { fix: Fix; label: string } | null {
  const { fix } = KINDS[what];
  if (fix === "detail" && room.small.length) {
    const n = room.small.reduce((sum, g) => sum + g.length, 0);
    return { fix: { do: "detail", groups: room.small }, label: `Turn ${n === 1 ? "1 small brush" : `${number(n)} small brushes`} into detail` };
  }
  if (fix === "still" && room.idle.length) return { fix: { do: "still", keys: room.idle }, label: `Make ${room.idle.length === 1 ? "1 prop" : `${number(room.idle.length)} props`} static` };
  return null;
}
export const fixGroup = (g: Group, what: What): Fix | null => (KINDS[what].fix === "props" && g.prop ? { do: "props", keys: g.keys, name: shortName(g.name) } : null);

export const DONE: Record<Fix["do"], string> = {
  props: "It is a prop now. If the next build finds a hole in the map, undo this.",
  detail: "The small brushes are detail now. If the next build finds a hole in the map, undo this.",
  still: "These props are part of the map now.",
};
