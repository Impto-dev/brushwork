import type { Item } from "./map";

export type Row =
  | { kind: "group"; key: string; label: string; count: number; open: boolean }
  | { kind: "item"; index: number; label: string; note: string };

export const WORLD_GROUP = "World brushes";

/** Which group an item is listed under. Brushes of an entity are listed as that entity. */
export const groupOf = (item: Item) => (item.kind === "brush" ? WORLD_GROUP : item.label || "No class");

/** What a thing is called in the lists. */
export function nameOf(item: Item): string {
  const short = (path: string) => path.split("/").pop()!.replace(/\.mdl$/, "");
  return (item.kind === "brush" ? short(item.label) : item.name || short(item.model) || item.label) || "No material";
}

/** The rows of the outliner: one group for the world and one for each class. */
export function outline(items: Item[], open: ReadonlySet<string>, search: string): Row[] {
  const find = search.trim().toLowerCase();
  const groups = new Map<string, number[]>();
  items.forEach((item, i) => {
    if (item.parent !== null) return;
    const text = `${item.label} ${item.name} ${item.model} #${item.id}`.toLowerCase();
    if (find && !text.includes(find)) return;
    const key = groupOf(item);
    const list = groups.get(key);
    if (list) list.push(i);
    else groups.set(key, [i]);
  });
  const keys = [...groups.keys()].sort((a, b) => Number(b === WORLD_GROUP) - Number(a === WORLD_GROUP) || a.localeCompare(b));
  const rows: Row[] = [];
  for (const key of keys) {
    const list = groups.get(key)!;
    // A search opens everything it found.
    const shown = open.has(key) || find !== "";
    rows.push({ kind: "group", key, label: key, count: list.length, open: shown });
    if (!shown) continue;
    for (const index of list) {
      rows.push({ kind: "item", index, label: nameOf(items[index]), note: `#${items[index].id}` });
    }
  }
  return rows;
}
