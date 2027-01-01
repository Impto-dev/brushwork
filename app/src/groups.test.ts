import { expect, test } from "vitest";
import { fromHex, groupRows, inOrder, isInside, toHex } from "./groups";
import type { Group, Item } from "./map";

const item = (key: number, label: string, some: Partial<Item> = {}) => ({ key, id: String(key), kind: label.includes("/") ? "brush" : "entity", label, name: "", model: "", parent: null, hidden: false, skipped: false, groups: [], land: [], ...some }) as unknown as Item;
const group = (id: number, name: string, parent: number | null = null): Group => ({ id, name, color: "1 2 3", parent });
const GROUPS = [group(5, "House"), group(8, "Lamps", 5), group(9, "Yard")];
const ITEMS = [
  item(1, "dev/wall", { groups: [5] }),
  item(2, "light", { groups: [8], hidden: true }),
  item(3, "prop_static", { model: "models/a/crate.mdl", groups: [77] }),
  item(4, "func_door", { groups: [5, 8] }),
  item(5, "dev/door", { parent: 3 }),
  item(6, "trigger_once"),
  item(7, "dev/trigger", { parent: 5 }),
  item(8, "dev/hill", { land: [0] }),
];
const rows = (...open: string[]) =>
  groupRows(ITEMS, GROUPS, new Set(open)).map((r) => (r.kind === "head" ? r.label : r.kind === "item" ? `${"-".repeat(r.depth)}${r.label}` : `${"-".repeat(r.depth)}${r.label} ${r.shown} ${r.keys.join(",")}`));

test("own groups come first, then what is in none, then the automatic ones", () => {
  expect(rows()).toEqual([
    "My groups",
    "House some 1,4,2",
    "Yard empty ",
    "Not in a group all 3,6,8",
    "Automatic",
    "World brushes all 1",
    "Terrain all 8",
    "Props all 3",
    "Lights none 2",
    "Triggers all 6",
    "Doors, buttons and more all 4",
  ]);
});

test("an open group shows the groups in it, then its things", () => {
  expect(rows("g5", "g8").slice(1, 8)).toEqual(["House some 1,4,2", "-Lamps some 2,4", "--light", "--func_door", "-wall", "-func_door", "Yard empty "]);
  expect(rows("a Props")).toContain("-crate");
});

test("a map without groups has only automatic ones", () => {
  const all = groupRows(ITEMS, [], new Set());
  expect(all.filter((r) => r.kind === "group" && !r.id.startsWith("a "))).toEqual([]);
});

test("a group can't go inside itself", () => {
  expect(isInside(GROUPS, 8, 5)).toBe(true);
  expect(isInside(GROUPS, 5, 5)).toBe(true);
  expect(isInside(GROUPS, 5, 8)).toBe(false);
  expect(isInside(GROUPS, null, 5)).toBe(false);
});

test("the tree in one list", () => expect(inOrder(GROUPS).map((g) => [g.group.id, g.depth])).toEqual([[5, 0], [8, 1], [9, 0]]));

test("colours go to the page and back", () => {
  expect(toHex("255 128 0")).toBe("#ff8000");
  expect(toHex("")).toBe("#a0a0a0");
  expect(fromHex("#ff8000")).toBe("255 128 0");
});
