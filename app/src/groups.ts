// Groups of things to show and hide together. Your own are kept in the map, as Hammer's visgroups.
// The automatic ones follow from what things are.
import type { Group, Item } from "./map";
import { nameOf } from "./outline";

/** Everything in a group is shown, nothing is, or some of it. */
export type Shown = "all" | "none" | "some" | "empty";

export type GroupRow =
  | { kind: "head"; label: string }
  | {
      kind: "group";
      /** "g5" for your own, "a Props" for an automatic one, "free" for what is in none. */
      id: string;
      /** Only for your own. */
      group: Group | null;
      label: string;
      depth: number;
      open: boolean;
      shown: Shown;
      /** Everything in it, and in the groups inside it. */
      keys: number[];
    }
  /** `group` is the one it is listed under. */
  | { kind: "item"; index: number; label: string; depth: number; group: string };

/** What is in the lists: brushes of an entity go with the entity. */
export const tops = (items: Item[]) => items.filter((i) => i.parent === null);

const starts = (...names: string[]) => (i: Item) => i.kind === "entity" && names.some((n) => i.label.toLowerCase().startsWith(n));

/** In the order they are listed. The first that fits is where a thing goes. */
const KINDS: [string, (i: Item, brushes: boolean) => boolean][] = [
  ["World brushes", (i) => i.kind === "brush" && !i.land.length],
  ["Terrain", (i) => i.kind === "brush"],
  ["Detail", starts("func_detail")],
  ["Props", starts("prop_")],
  ["Lights", starts("light", "env_sun", "point_spotlight")],
  ["Sounds", starts("ambient_", "env_soundscape")],
  ["Triggers", starts("trigger_")],
  ["Player starts", starts("info_player")],
  ["Doors, buttons and more", (_, brushes) => brushes],
  ["Other entities", () => true],
];

/** The automatic group of a thing. `brushes` is whether it is an entity made of brushes. */
export const kindOf = (item: Item, brushes: boolean) => KINDS.find(([, fits]) => fits(item, brushes))![0];

const shownOf = (list: Item[]): Shown => {
  const hidden = list.filter((i) => i.hidden).length;
  return !list.length ? "empty" : !hidden ? "all" : hidden === list.length ? "none" : "some";
};

/** The rows of the panel. */
export function groupRows(items: Item[], groups: Group[], open: ReadonlySet<string>): GroupRow[] {
  const top: number[] = [];
  const solids = new Set<number>();
  items.forEach((item, i) => (item.parent === null ? top.push(i) : solids.add(item.parent)));
  const rows: GroupRow[] = [];
  const known = new Set(groups.map((g) => g.id));
  const members = new Map<number, number[]>();
  const free: number[] = [];
  for (const i of top) {
    const own = [...new Set(items[i].groups)].filter((g) => known.has(g));
    if (!own.length) free.push(i);
    for (const g of own) {
      const list = members.get(g);
      if (list) list.push(i);
      else members.set(g, [i]);
    }
  }
  const add = (id: string, group: Group | null, label: string, depth: number, all: number[], own: number[], inside: Group[]) => {
    const isOpen = open.has(id);
    const list = all.map((i) => items[i]);
    rows.push({ kind: "group", id, group, label, depth, open: isOpen, shown: shownOf(list), keys: list.map((i) => i.key) });
    if (!isOpen) return;
    for (const g of inside) addOwn(g, depth + 1);
    for (const index of own) rows.push({ kind: "item", index, label: nameOf(items[index]), depth: depth + 1, group: id });
  };
  const children = (id: number | null) => groups.filter((g) => g.parent === id);
  const everything = (id: number): number[] => [...(members.get(id) ?? []), ...children(id).flatMap((g) => everything(g.id))];
  const addOwn = (g: Group, depth: number) => add(`g${g.id}`, g, g.name, depth, [...new Set(everything(g.id))], members.get(g.id) ?? [], children(g.id));

  rows.push({ kind: "head", label: "My groups" });
  for (const g of children(null)) addOwn(g, 0);
  if (groups.length && free.length) add("free", null, "Not in a group", 0, free, free, []);

  rows.push({ kind: "head", label: "Automatic" });
  const kinds = new Map<string, number[]>();
  for (const i of top) {
    const kind = kindOf(items[i], solids.has(i));
    const list = kinds.get(kind);
    if (list) list.push(i);
    else kinds.set(kind, [i]);
  }
  for (const [kind] of KINDS) {
    const list = kinds.get(kind);
    if (list) add(`a ${kind}`, null, kind, 0, list, list, []);
  }
  return rows;
}

/** Whether `inside` is the group itself or somewhere in it. */
export function isInside(groups: Group[], inside: number | null, group: number): boolean {
  for (let at = inside; at !== null; at = groups.find((g) => g.id === at)?.parent ?? null) if (at === group) return true;
  return false;
}

export const toHex = (color: string) => {
  const parts = (color.match(/\d+/g) ?? []).map(Number);
  return `#${[0, 1, 2].map((i) => Math.min(255, parts[i] ?? 160).toString(16).padStart(2, "0")).join("")}`;
};
export const fromHex = (hex: string) => [1, 3, 5].map((i) => parseInt(hex.slice(i, i + 2), 16)).join(" ");

/** The groups in the order of the tree, with how deep each is. */
export function inOrder(groups: Group[], parent: number | null = null, depth = 0): { group: Group; depth: number }[] {
  return groups.filter((g) => g.parent === parent).flatMap((group) => [{ group, depth }, ...inOrder(groups, group.id, depth + 1)]);
}
